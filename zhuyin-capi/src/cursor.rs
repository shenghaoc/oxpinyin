//! Zhuyin key access and cursor offsets.
//!
//! Read parsed keys and their raw input spans with [`zhuyin_get_zhuyin_key`]
//! and [`zhuyin_get_zhuyin_key_rest`]. [`zhuyin_get_zhuyin_offset`] maps an
//! input cursor to a lookup offset. [`zhuyin_get_left_zhuyin_offset`] and
//! [`zhuyin_get_right_zhuyin_offset`] move to the preceding key start or the next key end.
//!
//! Where the pin asserts in `_check_offset` (`zhuyin.cpp:1453`) or the
//! matrix index check (`phonetic_key_matrix.h:103`), the process aborts.

use std::ptr;
use std::sync::atomic::{AtomicU16, Ordering};

use crate::ffi::{backing_ref, borrow_or_return, write_if_nonnull};
use crate::state::instance_ref;
use crate::types::{ChewingKey, ChewingKeyRest, ZhuyinInstance};

/// The slot `zhuyin_get_zhuyin_key` hands out: the pin's function-local
/// `static ChewingKey key` (`zhuyin.cpp:1898`), one process-wide word that
/// every instance overwrites and that outlives every instance. An atomic
/// word keeps the Rust side free of a data race; the C side reads it
/// through the pointer, as it reads the pin's static.
static KEY_SLOT: AtomicU16 = AtomicU16::new(0);

/// The `ChewingKeyRest` twin of [`KEY_SLOT`] (`static ChewingKeyRest
/// key_rest`, `zhuyin.cpp:1921`): `m_raw_begin` then `m_raw_end`.
#[repr(C)]
struct KeyRestSlot {
    begin: AtomicU16,
    end: AtomicU16,
}

const _: () = {
    assert!(size_of::<KeyRestSlot>() == size_of::<ChewingKeyRest>());
    assert!(align_of::<KeyRestSlot>() == align_of::<ChewingKeyRest>());
    assert!(size_of::<AtomicU16>() == size_of::<ChewingKey>());
};

static KEY_REST_SLOT: KeyRestSlot = KeyRestSlot {
    begin: AtomicU16::new(0),
    end: AtomicU16::new(0),
};

/// Get the zhuyin key rest at an offset.
///
/// # C signature
/// ```c
/// bool zhuyin_get_zhuyin_key_rest(zhuyin_instance_t * instance,
///                                 size_t offset, ChewingKeyRest ** key_rest);
/// ```
///
/// Success writes a borrowed pointer to a static slot. All instances share this getter's slot.
/// Its contents change on the next successful call, and its storage outlives the instance. The
/// caller does not free it. An ordinary miss writes null. A null instance returns false without
/// writing.
///
/// # Aborts
///
/// On an empty matrix, an offset other than `SIZE_MAX` aborts. `SIZE_MAX` returns false.
/// A separator offset that fails the offset check also aborts (`zhuyin.cpp:1453`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `key_rest` is an
/// out-parameter. The serial-calls rule applies. The pointer written to `*key_rest` addresses a
/// process-wide slot, which the next call of this function overwrites.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_zhuyin_key_rest(
    instance: *mut ZhuyinInstance,
    offset: usize,
    key_rest: *mut *mut ChewingKeyRest,
) -> bool {
    if instance.is_null() {
        return false;
    }
    write_if_nonnull!(key_rest, ptr::null_mut());

    // SAFETY: `instance` is non-null and was produced by
    // `zhuyin_alloc_instance`; this call only reads the instance and writes
    // only the process-wide key slot.
    let inst = unsafe { instance_ref(instance) };
    let Some(found) = inst.core.key_at(oxpinyin::input::Column::from_abi(offset)) else {
        return false;
    };
    // `m_raw_begin`/`m_raw_end` are `guint16` (`chewing_key.h:102-103`),
    // and the pin's `int` positions narrow into them mod 2^16: past byte
    // 65535 the positions wrap, as the pin's do (`docs/findings/upstream-divergences.md#key-positions-past-byte-65535`).
    KEY_REST_SLOT
        .begin
        .store(found.begin.get() as u16, Ordering::Relaxed);
    KEY_REST_SLOT
        .end
        .store(found.end.get() as u16, Ordering::Relaxed);
    // The returned pointer refers to the static slot above.
    write_if_nonnull!(
        key_rest,
        ptr::addr_of!(KEY_REST_SLOT)
            .cast_mut()
            .cast::<ChewingKeyRest>()
    );
    true
}

/// Get the begin/end byte positions of a zhuyin key rest.
///
/// # C signature
/// ```c
/// bool zhuyin_get_zhuyin_key_rest_positions(zhuyin_instance_t * instance,
///                                           ChewingKeyRest * key_rest,
///                                           guint16 * begin, guint16 * end);
/// ```
///
/// The pin's body never reads the instance (`zhuyin.cpp:1930-1941`): a NULL
/// instance is a defined call there, so it is unused here. The key-rest
/// pointer is read only to fill a non-NULL `begin` or `end`, so a NULL one
/// answers `true` when both are NULL and `false` when either is not.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `key_rest` is a borrowed object and `begin` and
/// `end` are out-parameters. `_instance` is not read. `key_rest` is read only when `begin` or
/// `end` is not NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_zhuyin_key_rest_positions(
    _instance: *mut ZhuyinInstance,
    key_rest: *mut ChewingKeyRest,
    begin: *mut u16,
    end: *mut u16,
) -> bool {
    // The pin reads `key_rest` only to fill a non-NULL `begin` or `end`
    // (`zhuyin.cpp:1930-1940`).
    if key_rest.is_null() && (!begin.is_null() || !end.is_null()) {
        return false;
    }

    write_if_nonnull!(begin, {
        // SAFETY: A requested output implies the checked key rest is non-null.
        // The caller supplies the key rest returned by zhuyin_get_zhuyin_key_rest.
        unsafe { (*key_rest).begin }
    });
    write_if_nonnull!(end, {
        // SAFETY: The same checked key-rest pointer supplies the end field.
        unsafe { (*key_rest).end }
    });
    true
}

/// Get the raw byte length of a zhuyin key rest.
///
/// # C signature
/// ```c
/// bool zhuyin_get_zhuyin_key_rest_length(zhuyin_instance_t * instance,
///                                        ChewingKeyRest * key_rest,
///                                        guint16 * length);
/// ```
///
/// Returns false without writing for a null key rest. Otherwise, writes the unsigned
/// 16-bit difference between end and begin if requested and returns true. The instance
/// is unused (`zhuyin.cpp:1942-1946`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `key_rest` is a borrowed object and `length` is
/// an out-parameter. `_instance` is not read.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_zhuyin_key_rest_length(
    _instance: *mut ZhuyinInstance,
    key_rest: *mut ChewingKeyRest,
    length: *mut u16,
) -> bool {
    let rest = borrow_or_return!(key_rest, backing_ref, false);
    write_if_nonnull!(length, rest.end.wrapping_sub(rest.begin));
    true
}

/// Get the zhuyin key at an offset.
///
/// # C signature
/// ```c
/// bool zhuyin_get_zhuyin_key(zhuyin_instance_t * instance,
///                            size_t offset, ChewingKey ** key);
/// ```
///
/// Success writes a borrowed pointer to a static slot. All instances share this getter's slot.
/// Its contents change on the next successful call, and its storage outlives the instance. The
/// caller does not free it. An ordinary miss writes null. A null instance returns false without
/// writing.
///
/// # Aborts
///
/// On an empty matrix, an offset other than `SIZE_MAX` aborts. `SIZE_MAX` returns false.
/// A separator offset that fails the offset check also aborts (`zhuyin.cpp:1453`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `key` is an
/// out-parameter. The serial-calls rule applies. The pointer written to `*key` addresses a
/// process-wide slot, which the next call of this function overwrites.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_zhuyin_key(
    instance: *mut ZhuyinInstance,
    offset: usize,
    key: *mut *mut ChewingKey,
) -> bool {
    if instance.is_null() {
        return false;
    }
    write_if_nonnull!(key, ptr::null_mut());

    // SAFETY: `instance` is non-null and was produced by
    // `zhuyin_alloc_instance`; this call only reads the instance and writes
    // only the process-wide key slot.
    let inst = unsafe { instance_ref(instance) };
    let Some(found) = inst.core.key_at(oxpinyin::input::Column::from_abi(offset)) else {
        return false;
    };
    let packed = found.key.to_packed();
    KEY_SLOT.store(packed, Ordering::Relaxed);
    // The returned pointer refers to the static slot above.
    write_if_nonnull!(key, KEY_SLOT.as_ptr().cast::<ChewingKey>());
    true
}

/// Get the lookup offset from a user cursor position.
///
/// # C signature
/// ```c
/// bool zhuyin_get_zhuyin_offset(zhuyin_instance_t * instance,
///                               size_t cursor, size_t * offset);
/// ```
///
/// Clamp the byte cursor to the parsed length. Search backward from that column, including it,
/// for a nonempty matrix column, and stop at zero. Then move the result backward across zero-key
/// separator columns. The result can be the start of the key at the cursor, or the parsed
/// length. It is not always the start of the preceding syllable. Success writes the lookup
/// offset. Failure leaves the output untouched.
///
/// # Aborts
///
/// A positive clamped cursor on an empty key matrix aborts.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `offset` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_zhuyin_offset(
    instance: *mut ZhuyinInstance,
    cursor: usize,
    offset: *mut usize,
) -> bool {
    let inst = borrow_or_return!(instance, instance_ref, false);
    // The pin clamps the cursor to the parsed length and reads
    // `get_column_size` at each position from there down. A parse that
    // consumed bytes but placed no key (apostrophes only) leaves the matrix
    // empty (`fill_matrix`, `phonetic_key_matrix.cpp:34-38`), and the first
    // read asserts (`phonetic_key_matrix.h:103`; register row 66), in the
    // library.
    let normalized = inst
        .core
        .lookup_offset(oxpinyin::input::InputPos::from_abi(cursor));
    write_if_nonnull!(offset, normalized.get());
    true
}

/// Get the left offset from a lookup offset.
///
/// # C signature
/// ```c
/// bool zhuyin_get_left_zhuyin_offset(zhuyin_instance_t * instance,
///                                    size_t offset, size_t * left);
/// ```
///
/// Write the start of the preceding key, or zero if none ends at this offset. Returns true on
/// success. An ordinary failure leaves the output untouched.
///
/// # Aborts
///
/// An offset that reaches an invalid matrix column or fails the separator check aborts.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `left` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_left_zhuyin_offset(
    instance: *mut ZhuyinInstance,
    offset: usize,
    left: *mut usize,
) -> bool {
    let inst = borrow_or_return!(instance, instance_ref, false);
    // The library asserts where the pin does: `_check_offset`'s read of
    // column `offset - 1` past the matrix (`phonetic_key_matrix.h:103`) and
    // its zero-key answer (register rows 14 and 66).
    let result = inst
        .core
        .left_offset(oxpinyin::input::Column::from_abi(offset));
    write_if_nonnull!(left, result.get());
    true
}

/// Get the right offset from a lookup offset.
///
/// # C signature
/// ```c
/// bool zhuyin_get_right_zhuyin_offset(zhuyin_instance_t * instance,
///                                     size_t offset, size_t * right);
/// ```
///
/// Write the end of the next key, skipping leading separator columns. Returns false when no key
/// starts there. Returns true on success. An ordinary failure leaves the output untouched.
///
/// # Aborts
///
/// An offset that reaches an invalid matrix column or fails the separator check aborts. On an
/// empty matrix any offset aborts.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `right` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_right_zhuyin_offset(
    instance: *mut ZhuyinInstance,
    offset: usize,
    right: *mut usize,
) -> bool {
    let inst = borrow_or_return!(instance, instance_ref, false);
    // The library asserts where the pin does: the loop's read of column
    // `offset` past the matrix, an empty matrix included
    // (`phonetic_key_matrix.h:103`), and `_check_offset`'s zero-key answer
    // (register rows 14 and 66).
    let Some(result) = inst
        .core
        .right_offset(oxpinyin::input::Column::from_abi(offset))
    else {
        // The pin's own graceful `false` (`pinyin.cpp:3087-3088`,
        // `zhuyin.cpp:2050-2051`).
        return false;
    };
    write_if_nonnull!(right, result.get());
    true
}
