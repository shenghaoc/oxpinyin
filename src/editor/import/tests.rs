//! Native import planning (074a2219 pinyin.cpp:536-608, zhuyin.cpp:422-492), and the import
//! iterator's length gate and add calls, shared by both C-ABI facades.
// Read faults need nextest's separate process for each test.
use super::*;
use crate::dictionary::ucs4::PhraseText;
use crate::dictionary::user::{PinyinKey, toned_key};
use crate::dictionary::vocab::USER_DICTIONARY;
use crate::editor::tests::test_fixture::{native_fixture::*, *};
use crate::input::syllable_key::SyllableKey;

/// The GBK system library of the committed mini tables.
const GBK: u8 = 2;

/// `count` keys of the syllable `a`, tone 1.
fn keys(count: usize) -> Vec<PinyinKey> {
    let syllable = SyllableKey::from_text("a").expect("syllable").index();
    vec![toned_key(syllable, 1).expect("key"); count]
}

// 074a2219 pinyin.cpp:536–608 checks nonempty matching phrase and key lengths.
// The public import answers only `false`; the probe shows that the plan is the
// refusal, not an add.
#[rstest::rstest]
#[case::empty("", 0)]
#[case::fewer_keys("阿阿", 1)]
#[case::sixteen_characters("阿阿阿阿阿阿阿阿阿阿阿阿阿阿阿阿", 16)]
fn the_length_gate_refuses_before_the_phrase_table(#[case] phrase: &str, #[case] count: usize) {
    let user = tempfile::tempdir().expect("user dir");
    let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), user.path());
    let reading = vec!["a1"; count].join("'");
    assert_eq!(
        pinyin_import_keys(&reading).map(|keys| keys.len()),
        Some(count)
    );
    assert_eq!(
        context.import(
            USER_DICTIONARY,
            PhraseText::from(phrase),
            reading.as_bytes(),
            None
        ),
        Ok(false)
    );
    assert!(matches!(
        context.probe_import(USER_DICTIONARY, PhraseText::from(phrase), keys(count)),
        Ok(ImportPlan::Refuse)
    ));
}

// 074a2219 pinyin.cpp:536–608 reuses the token of the target library.
#[test]
fn a_committed_user_add_is_the_same_library_token_of_the_next_plan() {
    let user = tempfile::tempdir().expect("user dir");
    let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), user.path());
    let phrase = PhraseText::from("阿阿");
    let ImportPlan::Add {
        phrase: planned,
        keys: planned_keys,
        original: None,
    } = context.plan_add(USER_DICTIONARY, phrase.clone(), keys(2))
    else {
        panic!("a new user phrase is added with no same-library token");
    };
    assert!(context.commit_import(USER_DICTIONARY, &planned, &planned_keys, None, None));
    let ImportPlan::Add { original, .. } = context.plan_add(USER_DICTIONARY, phrase, keys(2))
    else {
        panic!("the phrase adds again");
    };
    let token = original.expect("the phrase table holds the committed add");
    assert_eq!(
        crate::dictionary::vocab::phrase_index_library_index(token),
        USER_DICTIONARY
    );
}

// Rust contract: commit_import refuses an unloaded system library.
#[test]
fn an_add_into_an_unloaded_system_library_is_refused() {
    let user = tempfile::tempdir().expect("user dir");
    let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), user.path());
    assert!(context.unload_phrase_library(GBK));
    let phrase = PhraseText::from("阿阿");
    assert!(!context.commit_import(GBK, &phrase, &keys(2), None, None));
}

// 074a2219 novel_types.h:45–46 extracts the library nibble.
#[test]
fn an_import_finds_the_token_of_its_library_under_high_bits() {
    let user = TempUserDir::new("tagged-import");
    let token = saved_user_phrase(&user.path);
    set_phrase_table_row(&user.path, "龘龘", &[token | 0x8000_0000]);
    let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
    assert_eq!(tokens(&context, "龘龘"), [token | 0x8000_0000]);
    assert!(
        matches!(plan(&context, 7, "龘龘", "da4'da4"), ImportPlan::Add {original: Some(found), ..} if found == token | 0x8000_0000)
    );
    assert!(context.can_import(7, &PhraseText::from("龘龘"), b"da4'da4"));
    assert_eq!(
        import_native(&mut context, 7, &[("龘龘", "da4'da4", 5)]),
        [true]
    );
    assert_eq!(tokens(&context, "龘龘"), [token | 0x8000_0000]);
    assert_eq!(
        context.runtime.user_store().user_pronunciation_count(token),
        Some(2)
    );
}

// 074a2219 pinyin.cpp:536–608 asserts on two target-library tokens.
#[test]
#[should_panic(expected = "the pin asserts at pinyin.cpp:554")]
fn import_refuses_two_tokens_of_one_library_under_high_bits() {
    let user = TempUserDir::new("tagged-import-duplicate");
    native_context::<crate::editor::Pinyin>(&system_dir(), &user.path).finish();
    set_phrase_table_row(&user.path, "你好", &[0x0700_0001, 0x8700_0002]);
    let context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
    assert!(!context.can_import(7, &PhraseText::from("你好"), b"ni'hao"));
    let _ = plan(&context, 7, "你好", "ni'hao");
}

// 074a2219 pinyin.cpp:536–608 reduces the token list before the library check.
#[test]
#[should_panic(expected = "the pin asserts at phrase_large_table3.h:95")]
fn an_import_refuses_five_tokens_before_the_library_refusal() {
    let user = TempUserDir::new("combined-unused-index");
    let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
    for library in 1..=5 {
        assert_eq!(
            import_native(&mut context, library, &[("你好", "ni3'hao3", 100_000)]),
            [true]
        );
    }
    assert!(!context.can_import(8, &PhraseText::from("你好"), b"ni3'hao3"));
    let _ = plan(&context, 8, "你好", "ni3'hao3");
}

// 074a2219 pinyin.cpp:536–608 checks the item behind the existing token.
#[test]
#[should_panic(expected = "the pin asserts at pinyin.cpp:568")]
fn adding_a_user_phrase_again_after_a_reload_refuses_the_missing_item() {
    let user = TempUserDir::new("reload-reuse");
    let mut context = native_context::<crate::editor::Zhuyin>(&system_dir(), &user.path);
    let phrase = PhraseText::from("好你");
    assert!(context.can_import(7, &phrase, "ㄏㄠˇ ㄋㄧˇ".as_bytes()));
    assert_eq!(
        import_native(&mut context, 7, &[("好你", "ㄏㄠˇ ㄋㄧˇ", 50)]),
        [true]
    );
    assert!(context.unload_phrase_library(7));
    assert!(context.load_phrase_library(7, &mut crate::editor::tests::test_fixture::print_event));
    assert!(!context.can_import(7, &phrase, "ㄏㄠˇ ㄋㄧˇ".as_bytes()));
    let _ = plan(&context, 7, "好你", "ㄏㄠˇ ㄋㄧˇ");
}

// 074a2219 pinyin.cpp:536–608 checks both stored length and words.
#[rstest::rstest]
#[case::length("你好嗷", "ni'hao'ao", "nihao")]
#[case::text("你們", "ni'men", "nihao")]
#[should_panic(expected = "the pin asserts at pinyin.cpp:568")]
fn an_index_token_with_another_item_refuses_import(
    #[case] other: &str,
    #[case] reading: &str,
    #[case] imported: &str,
) {
    let user = TempUserDir::new("redirected-import");
    let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
    assert_eq!(
        import_native(&mut context, 7, &[(other, reading, 1)]),
        [true]
    );
    let token = context
        .user_store()
        .token_for_phrase(other)
        .unwrap()
        .unwrap();
    assert_eq!(
        context.save_user(&mut crate::editor::tests::test_fixture::print_event),
        Ok(())
    );
    context.finish();
    drop(context);
    set_phrase_table_row(&user.path, "你好", &[token]);
    let context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
    let _ = plan(&context, 7, "你好", imported);
}

// 074a2219 pinyin.cpp:588–608 requires a target sub-index. A phrase-table value with a
// partial token tail under the phrase, in the user table or the system table, refuses with
// the import error before any change (register row 101): the pin's entry walk reads past
// it (phrase_large_table3.cpp:32–39). The check's answer does not change.
#[test]
fn an_import_into_a_slot_without_a_sub_index_is_refused() {
    let system = TempSystemDir::new("import-no-sub-index");
    let user = TempUserDir::new("import-no-sub-index");
    let mut context = native_context::<crate::editor::Pinyin>(&system.path, &user.path);
    for library in [0, 15, 16, 255] {
        assert!(matches!(
            plan(&context, library, "你好", "nihao"),
            ImportPlan::Refuse
        ));
        assert_eq!(
            import_native(&mut context, library, &[("你好", "nihao", 1)]),
            [false]
        );
    }
    assert_eq!(export_native(&context, 7), []);
    let shipped = tokens(&context, "你");
    assert_eq!(shipped.len(), 1);
    assert_eq!(tokens(&context, "他"), []);
    context.finish();
    drop(context);
    // A partial tail in the user table under `你`, which library 1 ships, and one in
    // the system table under `他`, which no library ships.
    set_phrase_table_value(&user.path, "你", &[0x05, 0x00, 0x00, 0x01, 0x09]);
    set_system_phrase_table_value(&system.path, "他", &[0x05, 0x00, 0x00, 0x02, 0x09]);
    let mut context = native_context::<crate::editor::Pinyin>(&system.path, &user.path);
    for (text, reading) in [("你", "ni3"), ("他", "ta1")] {
        let phrase = PhraseText::from(text);
        for library in [1, 7] {
            assert!(context.can_import(library, &phrase, reading.as_bytes()));
            assert!(matches!(
                plan(&context, library, text, reading),
                ImportPlan::PartialPhraseTable
            ));
            assert_eq!(
                context.import(library, phrase.clone(), reading.as_bytes(), None),
                Err(ImportError::PartialPhraseTable)
            );
        }
    }
    assert_eq!(tokens(&context, "你"), shipped);
    assert_eq!(tokens(&context, "他"), []);
    assert_eq!(export_native(&context, 7), []);
}

// 074a2219 pinyin.cpp:303–321,377–392 loads libraries according to their configured type.
#[test]
fn a_user_file_row_at_a_system_index_is_read_and_imported_into() {
    use crate::dictionary::data::phrase_library::{ChunkItem, build_chunk};
    let system = TempSystemDir::new("gb-user-file");
    let conf = std::fs::read_to_string(system.path.join("table.conf")).unwrap();
    let row = "default GB_DICTIONARY gb_char.table gb_char.bin gb_char.dbin SYSTEM_FILE";
    assert!(conf.contains(row));
    system.write(
        "table.conf",
        &conf.replace(row, "default GB_DICTIONARY NULL NULL gb_user.bin USER_FILE"),
    );
    let user = TempUserDir::new("gb-user-file-user");
    write_user_conf(&user.path, &system.path);
    std::fs::write(
        user.path.join("gb_user.bin"),
        build_chunk(&[(
            1,
            &ChunkItem {
                phrase: vec![u32::from('你')],
                unigram: 17,
                prons: vec![(vec![0x302b], 5)],
            },
        )])
        .unwrap(),
    )
    .unwrap();
    let mut context = native_context::<crate::editor::Pinyin>(&system.path, &user.path);
    assert_eq!(unigram(&context, 0x0100_0001), Some(17));
    assert_eq!(
        context.runtime.dict().token_text(0x0100_0001),
        Some("你".into())
    );
    assert_eq!(unigram(&context, 0x0100_0002), None);
    assert_eq!(
        import_native(&mut context, 1, &[("测测", "ce4'ce4", 5)]),
        [true]
    );
    assert!(unigram(&context, 0x0100_0002).is_some());
}
