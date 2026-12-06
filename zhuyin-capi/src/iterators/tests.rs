#![expect(
    clippy::undocumented_unsafe_blocks,
    reason = "each call passes handles and buffers from this test's own fixture, under the contract in the function's # Safety section"
)]

use crate::iterators::{
    zhuyin_begin_add_phrases, zhuyin_end_add_phrases, zhuyin_iterator_add_phrase,
};

use crate::dict::zhuyin_token_get_phrase;

use crate::test_support::{TempUserDir, close, cstr, open_with_user, take_sentence, tokens_of};

use oxpinyin::__internal::vocab::USER_DICTIONARY;

/// libzhuyin's import parses the reading with `ZhuyinDirectParser2` under
/// `USE_TONE | FORCE_TONE` (`zhuyin.cpp:515-523` at 074a2219). The parser splits on `' '` and
/// `'\''` and skips any run of them (`storage/zhuyin_parser2.cpp:914-960`), so an apostrophe and
/// a trailing space change nothing. A leading separator leaves an empty first key, which
/// `parse_one_key` refuses (`:866-867`), and an initial alone parses no key: the phrase's
/// length then differs from the key count, and the add answers false (`zhuyin.cpp:525`). Pin
/// Pin observations `zhuyin-import/run`,
/// `zhuyin-import/leading` and `zhuyin-import/initial` (the run's new library-7 token stored
/// `ㄋㄧˇ ㄏㄠˇ`; the others stored nothing).
#[test]
fn the_import_parser_skips_separator_runs_and_refuses_a_leading_one() {
    for (phrase, reading, added) in [
        ("你好", "ㄋㄧˇ' ㄏㄠˇ ", true),
        ("你好", " ㄋㄧˇ ㄏㄠˇ", false),
        ("你", "ㄋ", false),
    ] {
        let user_dir = TempUserDir::new("import-separators");
        let (context, instance) = open_with_user(&user_dir.path);
        let iter = unsafe { zhuyin_begin_add_phrases(context, USER_DICTIONARY) };
        assert!(!iter.is_null());
        assert_eq!(
            unsafe {
                zhuyin_iterator_add_phrase(iter, cstr(phrase).as_ptr(), cstr(reading).as_ptr(), 5)
            },
            added,
            "{reading:?}"
        );
        unsafe { zhuyin_end_add_phrases(iter) };
        // SAFETY: `instance` was opened above and is not yet freed; only this thread calls into it.
        let stored: Vec<u32> = unsafe { tokens_of(instance, phrase) }
            .into_iter()
            .filter(|&token| {
                oxpinyin::__internal::vocab::phrase_index_library_index(token) == USER_DICTIONARY
            })
            .collect();
        if added {
            let [token] = stored[..] else {
                panic!("expected one stored phrase: {stored:?}");
            };
            let mut len = 0;
            let mut words = std::ptr::null_mut();
            assert!(unsafe {
                zhuyin_token_get_phrase(instance, token, &raw mut len, &raw mut words)
            });
            assert_eq!(len as usize, phrase.chars().count());
            // SAFETY: `take_sentence` asserts that `words` is not NULL before it reads it. A
            // true result with a non-NULL `words` gives the NUL-terminated GLib string that the
            // getter allocated for this caller, who frees it only here.
            assert_eq!(unsafe { take_sentence(words) }, phrase);
            // One reading: the two keys of the import, and its count.
            let mut readings = 0;
            assert!(unsafe {
                crate::dict::zhuyin_token_get_n_pronunciation(instance, token, &raw mut readings)
            });
            assert_eq!(readings, 1);
            // SAFETY: a new GLib array of two-byte elements, freed below.
            let keys = unsafe { glib_sys::g_array_new(0, 0, 2) };
            assert!(unsafe {
                crate::dict::zhuyin_token_get_nth_pronunciation(instance, token, 0, keys.cast())
            });
            // SAFETY: the getter filled the array with packed two-byte keys.
            let packed = unsafe {
                std::slice::from_raw_parts((*keys).data.cast::<u16>(), (*keys).len as usize)
            }
            .to_vec();
            // SAFETY: the array is this test's own and is not used again.
            unsafe { glib_sys::g_array_free(keys, 1) };
            let key = |spelling: &str| {
                oxpinyin::input::PhoneticKey {
                    tone: 3,
                    ..oxpinyin::__internal::chewing_key_from_pinyin(spelling).expect("a syllable")
                }
                .to_packed()
            };
            assert_eq!(packed, [key("ni"), key("hao")]);
            let mut frequency = 0;
            assert!(unsafe {
                crate::dict::zhuyin_token_get_unigram_frequency(instance, token, &raw mut frequency)
            });
            // The import stores the count times `unigram_factor`, 3 (`zhuyin.cpp:408`, `:491`).
            assert_eq!(frequency, 5 * 3);
        } else {
            assert!(stored.is_empty(), "{reading:?}");
        }
        // SAFETY: `context` was opened above and is not yet freed; `instance` was opened above and
        // is not yet freed; nothing uses either handle after this call; only this thread calls into
        // them.
        unsafe { close(context, instance) };
    }
}
