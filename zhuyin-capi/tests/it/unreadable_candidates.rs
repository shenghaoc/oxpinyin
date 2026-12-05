//! C API regressions for a searched token whose phrase item is absent.
#![allow(unsafe_code)]
#![expect(
    clippy::undocumented_unsafe_blocks,
    reason = "each call passes handles and buffers from this test's own fixture, under the contract in the function's # Safety section"
)]

use std::ffi::CString;

use std::ptr;

use oxzhuyin_capi::candidates::zhuyin_get_candidate;
use oxzhuyin_capi::candidates::zhuyin_get_candidate_string;
use oxzhuyin_capi::candidates::zhuyin_get_n_candidate;
use oxzhuyin_capi::context::zhuyin_fini;
use oxzhuyin_capi::context::zhuyin_init;
use oxzhuyin_capi::sentence::zhuyin_guess_candidates_after_cursor;
use oxzhuyin_capi::sentence::zhuyin_guess_candidates_before_cursor;

use crate::support::{zhuyin_alloc_instance, zhuyin_free_instance, zhuyin_parse_more_chewings};

fn check_row(case: fixture::Case, before_cursor: bool) {
    let (system, user) = fixture::dirs(case);
    let user_path = CString::new(user.path().as_os_str().as_encoded_bytes()).unwrap();
    let path = CString::new(system.path().as_os_str().as_encoded_bytes()).unwrap();
    let context = unsafe { zhuyin_init(path.as_ptr(), user_path.as_ptr()) };
    assert!(!context.is_null());
    let instance = unsafe { zhuyin_alloc_instance(context.cast()) };
    assert!(!instance.is_null());
    assert_eq!(
        unsafe { zhuyin_parse_more_chewings(instance, c"su3".as_ptr()) },
        3
    );
    let instance = instance.cast();
    if before_cursor {
        assert!(unsafe { zhuyin_guess_candidates_before_cursor(instance, 3) });
    } else {
        assert!(unsafe { zhuyin_guess_candidates_after_cursor(instance, 0) });
    }
    let mut count = 0;
    assert!(unsafe { zhuyin_get_n_candidate(instance, &raw mut count) });
    assert_eq!(
        count,
        u32::from(matches!(case, fixture::Case::Single | fixture::Case::Mixed))
    );
    if count == 1 {
        let mut row = ptr::null_mut();
        assert!(unsafe { zhuyin_get_candidate(instance, 0, &raw mut row) });
        let mut row_type = std::mem::MaybeUninit::uninit();
        assert!(unsafe {
            oxzhuyin_capi::candidates::zhuyin_get_candidate_type(
                instance,
                row,
                row_type.as_mut_ptr(),
            )
        });
        // SAFETY: a successful getter writes the type of the live row.
        let row_type = unsafe { row_type.assume_init() };
        assert_eq!(row_type as i32, if before_cursor { 3 } else { 2 });
        let mut string = c"sentinel".as_ptr();
        assert!(unsafe { zhuyin_get_candidate_string(instance, row, &raw mut string) });
        assert_eq!(string.is_null(), matches!(case, fixture::Case::Single));
    }
    unsafe { zhuyin_free_instance(instance.cast()) };
    unsafe { zhuyin_fini(context) };
}

#[path = "../../../tests/support/mod.rs"]
mod chunk_fixture;

#[path = "../../../tests/support/unreadable_fixture.rs"]
mod fixture;

/// On both cursor paths, the sole row of an item removed by a journal is listed with a
/// NULL string: the failed read is ignored and one row reaches no `strcmp`
/// (`zhuyin.cpp:90`, `:1096-1105`, `:1335-1338`, `:1365-1390` at 074a2219).
#[test]
fn a_journal_remove_leaves_a_sole_null_row_on_both_cursor_paths() {
    use crate::support::{
        init_on, libraries_system, modify_header, plant_log, system_dir, zhuyin_get_candidate_type,
        zhuyin_parse_more_full_pinyins,
    };
    let scratch = tempfile::tempdir().unwrap();
    let total = 1000_u32;
    let system = libraries_system(
        &system_dir(),
        scratch.path(),
        &[
            (1, "gb_char.bin", &[(&[0x7532], &[0x1081], 100)], total),
            (2, "gbk_char.bin", &[], 0),
            (3, "opengram.bin", &[], 0),
            (4, "merged.bin", &[], 0),
        ],
    );
    // Token 0x01000001 as `libraries_system` stores it: the length and
    // reading count, the unigram, the text, the key and the reading's count.
    let item = [
        &[1_u8, 1][..],
        &100_u32.to_le_bytes(),
        &0x7532_u32.to_le_bytes(),
        &0x1081_u16.to_le_bytes(),
        &10_u32.to_le_bytes(),
    ]
    .concat();
    let remove = [
        &2_u32.to_le_bytes()[..],
        &0x0100_0001_u32.to_le_bytes(),
        &u16::try_from(item.len()).unwrap().to_le_bytes(),
        &item,
    ]
    .concat();
    for removed in [false, true] {
        for before_cursor in [false, true] {
            let user = tempfile::tempdir().unwrap();
            let log = if removed { &remove[..] } else { &[] };
            plant_log(
                user.path(),
                "gb_char.dbin",
                &[&modify_header(0, total, total)[..], log].concat(),
            );
            let context = init_on(&system, Some(user.path()));
            assert!(!context.is_null());
            let instance = unsafe { zhuyin_alloc_instance(context) };
            assert_eq!(
                unsafe { zhuyin_parse_more_full_pinyins(instance, c"ba1".as_ptr()) },
                3
            );
            if before_cursor {
                assert!(unsafe { zhuyin_guess_candidates_before_cursor(instance, 3) });
            } else {
                assert!(unsafe { zhuyin_guess_candidates_after_cursor(instance, 0) });
            }
            let mut count = 0;
            assert!(unsafe { zhuyin_get_n_candidate(instance, &raw mut count) });
            assert_eq!(count, 1, "removed {removed}, before {before_cursor}");
            let mut row = ptr::null_mut();
            assert!(unsafe { zhuyin_get_candidate(instance, 0, &raw mut row) });
            let mut row_type = std::mem::MaybeUninit::uninit();
            assert!(unsafe { zhuyin_get_candidate_type(instance, row, row_type.as_mut_ptr()) });
            // SAFETY: a successful getter writes the type of the live row.
            let row_type = unsafe { row_type.assume_init() };
            assert_eq!(row_type as i32, if before_cursor { 3 } else { 2 });
            let mut string = c"sentinel".as_ptr();
            assert!(unsafe { zhuyin_get_candidate_string(instance, row, &raw mut string) });
            // SAFETY: a non-null string from the successful getter is live and
            // NUL-terminated.
            let text = (!string.is_null()).then(|| {
                unsafe { std::ffi::CStr::from_ptr(string) }
                    .to_str()
                    .unwrap()
            });
            assert_eq!(
                text,
                (!removed).then_some("甲"),
                "removed {removed}, before {before_cursor}"
            );
            unsafe { zhuyin_free_instance(instance) };
            unsafe { zhuyin_fini(context) };
        }
    }
}

#[test]
fn a_sole_unreadable_after_cursor_row_has_a_null_string() {
    check_row(fixture::Case::Single, false);
}

#[test]
fn a_sole_unreadable_before_cursor_row_has_a_null_string() {
    check_row(fixture::Case::Single, true);
}

#[test]
fn two_unreadable_rows_are_omitted() {
    check_row(fixture::Case::Pair, false);
}

#[test]
fn a_readable_candidate_displaces_an_unreadable_candidate() {
    check_row(fixture::Case::Mixed, false);
}

#[cfg(unix)]
#[test]
fn zero_total_aborts_after_cursor() {
    let _ = crate::support::assert_aborts(
        "unreadable_candidates::zero_total_aborts_after_cursor",
        || {
            check_row(fixture::Case::Zero, false);
        },
    );
}

/// The user-table twin of `zero_total_aborts_after_cursor`: the item the
/// guess cannot read is in a user pinyin-index row. The pin searches the
/// user table after the system one in the same call (074a2219
/// `facade_chewing_table2.h:109-128`), so the unreadable item counts the
/// same way and the zero-total guess dies on it.
#[cfg(unix)]
#[test]
fn zero_total_aborts_on_an_unreadable_user_row() {
    let _ = crate::support::assert_aborts(
        "unreadable_candidates::zero_total_aborts_on_an_unreadable_user_row",
        || {
            check_row(fixture::Case::UserZero, false);
        },
    );
}

#[cfg(unix)]
#[test]
fn zero_total_aborts_before_cursor() {
    let _ = crate::support::assert_aborts(
        "unreadable_candidates::zero_total_aborts_before_cursor",
        || {
            check_row(fixture::Case::Zero, true);
        },
    );
}

use crate::support::zhuyin_unload_phrase_library;

/// The zhuyin twin of the pinyin facade's
/// `a_library_mask_does_not_read_extension_rows`. `zhuyin_unload_phrase_library`
/// unloads any library but TSI (`zhuyin.cpp:379-390` at 074a2219), and the
/// after-cursor loop searches `ni` alone for one syllable
/// (`zhuyin.cpp:1496-1513`), whose `SEARCH_CONTINUED` comes from the key's
/// DB read before any token or library check
/// (`chewing_large_table2_tkrzwdb.cpp:146-152`,
/// `chewing_large_table2_bdb.cpp:182-187`,
/// `chewing_large_table2_kyotodb.cpp:160-166`). The malformed `ni'hao` row
/// is never read. Unloaded, the GBK token is hidden; loaded, it is the sole
/// row with a NULL string.
#[test]
fn a_library_mask_does_not_read_extension_rows() {
    for (unload, expected) in [(false, 1), (true, 0)] {
        let (system, user) = fixture::dirs(fixture::Case::MaskedExtension);
        let user_path = CString::new(user.path().as_os_str().as_encoded_bytes()).unwrap();
        let path = CString::new(system.path().as_os_str().as_encoded_bytes()).unwrap();
        let context = unsafe { zhuyin_init(path.as_ptr(), user_path.as_ptr()) };
        assert!(!context.is_null());
        if unload {
            // SAFETY: context is a live C API handle.
            assert!(unsafe { zhuyin_unload_phrase_library(context.cast(), 2) });
        }
        // SAFETY: context is a live C API handle.
        let instance = unsafe { zhuyin_alloc_instance(context.cast()) };
        assert!(!instance.is_null());
        assert_eq!(
            // SAFETY: the instance is live and the input is NUL-terminated.
            unsafe { zhuyin_parse_more_chewings(instance, c"su3".as_ptr()) },
            3
        );
        let instance = instance.cast();
        assert!(
            unsafe { zhuyin_guess_candidates_after_cursor(instance, 0) },
            "unload {unload}"
        );
        let mut count = u32::MAX;
        assert!(unsafe { zhuyin_get_n_candidate(instance, &raw mut count) });
        assert_eq!(count, expected, "unload {unload}");
        if count == 1 {
            let mut row = ptr::null_mut();
            assert!(unsafe { zhuyin_get_candidate(instance, 0, &raw mut row) });
            let mut string = c"sentinel".as_ptr();
            assert!(unsafe { zhuyin_get_candidate_string(instance, row, &raw mut string) });
            assert!(string.is_null());
        }
        // SAFETY: the C API instance is live and freed exactly once.
        unsafe { zhuyin_free_instance(instance.cast()) };
        unsafe { zhuyin_fini(context) };
    }
}
