//! Input parsing for full pinyin, double pinyin, and chewing in an editor instance.
//!
//! The shared [`oxpinyin::editor::Instance`] applies the continue-or-restart
//! rule, selects the scheme, and parses the exact input. It also handles the
//! LUOMA and `SECONDARY_ZHUYIN` index schemes for both C libraries. Chewing parses clear
//! the caller's Zhuyin correction flags (`pinyin.cpp:1573,1589`).

use std::os::raw::c_char;

use crate::ffi::borrow_or_return;
use crate::state::{instance_mut, instance_ref};
use crate::types::{GChar, PinyinInstance};

/// Parse multiple full pinyins.
///
/// # C signature
/// ```c
/// size_t pinyin_parse_more_full_pinyins(pinyin_instance_t * instance,
///                                       const char * pinyins);
/// ```
///
/// Parse with the current scheme and replace the instance's parsed length and key matrix.
/// Returns the number of input bytes consumed, which may cover only a prefix. Returns zero for a
/// null instance or when no bytes were consumed.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `pinyins` is a
/// string. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_parse_more_full_pinyins(
    instance: *mut PinyinInstance,
    pinyins: *const c_char,
) -> usize {
    let mut inst = borrow_or_return!(instance, instance_mut, 0);
    // The pin parses the raw bytes: what follows an invalid sequence is
    // never reached (`input::parser_prefix`).
    let keys =
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(pinyins) }
        .map_or(&[][..], std::ffi::CStr::to_bytes);
    // The pin preserves candidate rows and strings across parsing; only a
    // candidate guess, reset or instance destruction invalidates them.
    inst.core
        .parse(oxpinyin::editor::PinyinInputMode::FullPinyin, keys)
        // Keys too long for the segment graph parse nothing: the pin's 0.
        .unwrap_or(0)
}

/// Parse multiple double pinyins.
///
/// # C signature
/// ```c
/// size_t pinyin_parse_more_double_pinyins(pinyin_instance_t * instance,
///                                         const char * pinyins);
/// ```
///
/// Parse with the current scheme and replace the instance's parsed length and key matrix.
/// Returns the number of input bytes consumed, which may cover only a prefix. Returns zero for a
/// null instance or when no bytes were consumed.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `pinyins` is a
/// string. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_parse_more_double_pinyins(
    instance: *mut PinyinInstance,
    pinyins: *const c_char,
) -> usize {
    let mut inst = borrow_or_return!(instance, instance_mut, 0);
    let keys =
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(pinyins) }
        .map_or(&[][..], std::ffi::CStr::to_bytes);
    inst.core
        .parse(oxpinyin::editor::PinyinInputMode::DoublePinyin, keys)
        // Keys too long for the segment graph parse nothing: the pin's 0.
        .unwrap_or(0)
}

/// Parse multiple chewing (bopomofo) inputs.
///
/// # C signature
/// ```c
/// size_t pinyin_parse_more_chewings(pinyin_instance_t * instance,
///                                    const char * chewings);
/// ```
///
/// Parse with the current scheme and replace the instance's parsed length and key matrix.
/// Returns the number of input bytes consumed, which may cover only a prefix. Returns zero for a
/// null instance or when no bytes were consumed.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `chewings` is a
/// string. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_parse_more_chewings(
    instance: *mut PinyinInstance,
    chewings: *const c_char,
) -> usize {
    let mut inst = borrow_or_return!(instance, instance_mut, 0);
    let keys =
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(chewings) }
        .map_or(&[][..], std::ffi::CStr::to_bytes);
    inst.core
        .parse(oxpinyin::editor::PinyinInputMode::Chewing, keys)
        // Keys too long for the segment graph parse nothing: the pin's 0.
        .unwrap_or(0)
}

/// Get the parsed length of the input.
///
/// # C signature
/// ```c
/// size_t pinyin_get_parsed_input_length(pinyin_instance_t * instance);
/// ```
///
/// Returns the byte count of raw input consumed by the most recent parse
/// call, `0` before any parse and after [`pinyin_reset`](crate::instance::pinyin_reset),
/// matching upstream `pinyin.cpp:1611-1613` and reset `pinyin.cpp:2692`.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle. The serial-calls rule
/// applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_get_parsed_input_length(instance: *mut PinyinInstance) -> usize {
    let inst = borrow_or_return!(instance, instance_ref, 0);
    inst.core.parsed_input_length()
}

/// Check whether an input key is in the current chewing keyboard scheme.
///
/// # C signature
/// ```c
/// bool pinyin_in_chewing_keyboard(pinyin_instance_t * instance,
///                                  const char key,
///                                  gchar *** symbols);
/// ```
///
/// Returns whether the selected keyboard maps this key. A null output checks membership only. A
/// hit writes a null-terminated symbol vector that the caller frees with `g_strfreev`. A miss
/// writes null. A null instance returns false without writing.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `symbols` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_in_chewing_keyboard(
    instance: *mut PinyinInstance,
    key: c_char,
    symbols: *mut *mut *mut GChar,
) -> bool {
    let inst = borrow_or_return!(instance, instance_mut, false);
    let mapped = &mut inst.state.scratch.symbols;
    mapped.clear();
    // `c_char` is `i8` on some targets and `u8` on others (aarch64
    // Linux among them); `as u8` is a lossless reinterpret on both,
    // and the cast is not "unnecessary" on the targets where it is
    // `i8`.
    #[allow(
        clippy::unnecessary_cast,
        clippy::cast_sign_loss,
        reason = "c_char is u8 on aarch64 Linux and i8 elsewhere, so a                   TryFrom conversion would fail to compile on one of them;                   the i8-to-u8 wrap is byte identity, and wrapped negatives                   (>= 0x80) match no keyboard table entry"
    )]
    inst.core.in_keyboard(key as u8, mapped);
    if symbols.is_null() {
        return !mapped.is_empty();
    }
    // `in_chewing_scheme` (`zhuyin_parser2.cpp:301-332`, `:496-544`,
    // `:798-851`): the symbols NULL, then the `GPtrArray` built with the
    // pin's GLib calls, handed out for `g_strfreev`; NULL with `false`
    // where no symbol matched.
    let vector = crate::ffi::symbol_vector(mapped);
    // SAFETY: Null-checked above.
    unsafe {
        *symbols = vector;
    }
    !mapped.is_empty()
}
