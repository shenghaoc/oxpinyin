//! Storage of user phrases with pronunciations from the current input.

use std::os::raw::{c_char, c_int};

use crate::types::PinyinInstance;

// pinyin.cpp:3578-3666, phonetic_key_matrix.h:102, pinyin.cpp:554.
/// Remember a user-provided phrase with its current pinyin context.
///
/// # C signature
/// ```c
/// bool pinyin_remember_user_input(pinyin_instance_t * instance,
///                                 const char * phrase,
///                                 gint count);
/// ```
///
/// Remember the phrase for each matching path through the current parse. A count of -1 selects
/// the default of 5; other counts are interpreted as unsigned. Returns true if at least one path
/// was added or merged. Invalid phrase length, missing tokens, no matching path or a store
/// refusal returns false. A later failure can return false after earlier paths were already
/// stored. The live change requires a separately armed save.
///
/// # Aborts
///
/// An empty key matrix aborts after all phrase characters resolve. A character resolving to
/// more than four tokens aborts. After a complete matching path, a whole phrase resolving to
/// more than four tokens aborts.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `phrase` is a
/// string. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_remember_user_input(
    instance: *mut PinyinInstance,
    phrase: *const c_char,
    count: c_int,
) -> bool {
    if instance.is_null() {
        return false;
    }

    let phrase = oxpinyin::abi::utf8_to_ucs4(
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(phrase) },
    )
    .unwrap_or_default();
    let count = (count != -1).then(|| u64::from(count.cast_unsigned()));
    // SAFETY: `instance` is non-null and was produced by `pinyin_alloc_instance`.
    // Serial calls grants exclusive access to its shared runtime for this call.
    let (core, ctx) = unsafe { crate::state::instance_core_and_context_mut(instance) };
    match ctx.core.remember_user_input(core, &phrase, count) {
        Ok(added) => added,
        Err(_) => {
            crate::ffi::log_warning("pinyin_remember_user_input: the lookup failed");
            false
        }
    }
}

#[cfg(test)]
mod tests;
