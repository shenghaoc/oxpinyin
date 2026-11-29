//! Auxiliary text around the cursor in the current input.
//!
//! Full-pinyin text separates syllable keys with spaces and places `|` at
//! the cursor. Double-pinyin and chewing text follows the selected scheme.

use crate::ffi::{borrow_or_return, strdup_raw, write_if_nonnull};
use crate::state::instance_mut;
use crate::types::{GChar, PinyinInstance};

/// Writes the auxiliary text through the caller's out-param. `render` writes the
/// prefix, the middle and the postfix into the instance's reused buffer; one
/// `g_strdup` then copies it, in place of the pin's final `g_strconcat(prefix,
/// middle, postfix, NULL)` (`pinyin.cpp:3431`, `:3509`, `:3569`). For an empty
/// matrix the copy is the `g_strdup("")` the pin writes with its `false` (`:3386`,
/// `:3445`, `:3523`). GLib allocates, so a failed allocation aborts as the pin's
/// does. Returns the pin's boolean.
///
/// # Safety
///
/// Under the crate-level rules, Out-parameters: a non-NULL output is aligned
/// and writable without conflicting with live borrows. Its contents need not be
/// initialized.
unsafe fn write_aux(
    aux_text: *mut *mut GChar,
    buffer: &mut String,
    render: impl FnOnce(&mut String) -> Result<bool, core::fmt::Error>,
) -> bool {
    buffer.clear();
    // A `String` sink does not fail.
    let answered = render(buffer).unwrap_or_else(|_| std::process::abort());
    buffer.push('\0');
    // SAFETY: `buffer` ends with the NUL pushed above and outlives the call.
    write_if_nonnull!(aux_text, unsafe { strdup_raw(buffer.as_ptr().cast()) });
    answered
}

/// Get auxiliary text for full pinyin display.
///
/// # C signature
/// ```c
/// bool pinyin_get_full_pinyin_auxiliary_text(pinyin_instance_t * instance,
///                                            size_t cursor,
///                                            gchar ** aux_text);
/// ```
///
/// Success writes the rendered text. An empty key matrix returns false and writes an allocated
/// empty string. Free either string with `g_free`. A null instance returns false without
/// writing.
///
/// # Aborts
///
/// A cursor walk that requires a key in an empty column aborts.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `aux_text` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_get_full_pinyin_auxiliary_text(
    instance: *mut PinyinInstance,
    cursor: usize,
    aux_text: *mut *mut GChar,
) -> bool {
    let inst = borrow_or_return!(instance, instance_mut, false);
    let core = &inst.core;

    // SAFETY: The entry point guarantees Out-parameters: a non-NULL output is aligned and writable
    // without conflicting with live borrows. Its contents need not be initialized.
    unsafe {
        write_aux(aux_text, &mut inst.state.scratch.text, |out| {
            core.full_pinyin_aux_text(oxpinyin::input::InputPos::from_abi(cursor), out)
        })
    }
}

/// Get auxiliary text for double pinyin display.
///
/// # C signature
/// ```c
/// bool pinyin_get_double_pinyin_auxiliary_text(pinyin_instance_t * instance,
///                                              size_t cursor,
///                                              gchar ** aux_text);
/// ```
///
/// Success writes the rendered text. An empty key matrix returns false and writes an allocated
/// empty string. Free either string with `g_free`. A null instance returns false without
/// writing.
///
/// # Aborts
///
/// A cursor walk that requires a key in an empty column aborts. A split beyond the two bytes of
/// a double-pinyin syllable also aborts.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `aux_text` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_get_double_pinyin_auxiliary_text(
    instance: *mut PinyinInstance,
    cursor: usize,
    aux_text: *mut *mut GChar,
) -> bool {
    let inst = borrow_or_return!(instance, instance_mut, false);
    let core = &inst.core;

    // SAFETY: The entry point guarantees Out-parameters: a non-NULL output is aligned and writable
    // without conflicting with live borrows. Its contents need not be initialized.
    unsafe {
        write_aux(aux_text, &mut inst.state.scratch.text, |out| {
            core.double_pinyin_aux_text(oxpinyin::input::InputPos::from_abi(cursor), out)
        })
    }
}

/// Get auxiliary text for chewing (bopomofo) display.
///
/// # C signature
/// ```c
/// bool pinyin_get_chewing_auxiliary_text(pinyin_instance_t * instance,
///                                        size_t cursor,
///                                        gchar ** aux_text);
/// ```
///
/// Success writes the rendered text. An empty key matrix returns false and writes an allocated
/// empty string. Free either string with `g_free`. A null instance returns false without
/// writing.
///
/// # Aborts
///
/// A cursor walk that requires a key in an empty column aborts.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `aux_text` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_get_chewing_auxiliary_text(
    instance: *mut PinyinInstance,
    cursor: usize,
    aux_text: *mut *mut GChar,
) -> bool {
    let inst = borrow_or_return!(instance, instance_mut, false);
    let core = &inst.core;

    // SAFETY: The entry point guarantees Out-parameters: a non-NULL output is aligned and writable
    // without conflicting with live borrows. Its contents need not be initialized.
    unsafe {
        write_aux(aux_text, &mut inst.state.scratch.text, |out| {
            core.chewing_aux_text(oxpinyin::input::InputPos::from_abi(cursor), out)
        })
    }
}

#[cfg(test)]
mod tests;
