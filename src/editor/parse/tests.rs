use crate::input::parser::{ZhuyinParser, ZhuyinScheme};

use super::*;

// Rust contract: exact_input joins keyboard keys and preserves their spans and tones.
#[test]
fn exact_input_joins_keys_with_apostrophes_and_spans_each_one() {
    let parse = ZhuyinParser::with_scheme(ZhuyinScheme::Standard)
        .parse_with_options(b"su3cl3", OptionBits::USE_TONE);
    let (text, segments) = exact_input(parse.keys());
    assert_eq!(text, "ni'hao");
    assert_eq!(segments.len(), 2);
    assert_eq!((segments[0].start(), segments[0].end()), (0, 2));
    assert_eq!((segments[1].start(), segments[1].end()), (3, 6));
    assert_eq!(segments[0].tone(), 3);
    assert_eq!(segments[1].tone(), 3);
    let no_keys: &[ZhuyinKey] = &[];
    let (empty, none) = exact_input(no_keys);
    assert!(empty.is_empty() && none.is_empty());
}

// From the facade-orchestration laws (see instance/tests.rs).
use crate::input::corrections::PinyinCorrections;

use crate::editor::tests::test_fixture::{pinyin_instance, zhuyin_instance};

// 074a2219 phonetic_key_matrix.cpp:30–84 places keys at their input columns.
#[test]
fn full_pinyin_parse_consumes_and_keys_sit_at_their_syllable_starts() {
    let (context, mut inst) = pinyin_instance();
    assert_eq!(
        context.bind_instance(&mut inst).parse_full_more("nihao"),
        Ok(5)
    );
    assert_eq!(context.bind_instance(&mut inst).parsed_len, 5);
    assert!(context.bind_instance(&mut inst).session.is_composing());
    let ni = context
        .bind_instance(&mut inst)
        .key_at(0)
        .expect("a key starts at 0");
    assert_eq!((ni.text, ni.begin, ni.end), ("ni", 0, 2));
    let hao = context
        .bind_instance(&mut inst)
        .key_at(2)
        .expect("a key starts at 2");
    assert_eq!((hao.text, hao.begin, hao.end), ("hao", 2, 5));
    assert!(
        context.bind_instance(&mut inst).key_at(1).is_none(),
        "a mid-syllable column is empty"
    );
    assert!(
        context.bind_instance(&mut inst).key_at(5).is_none(),
        "the reserved slot answers nothing"
    );
}

// 074a2219 phonetic_key_matrix.cpp:30–84 represents a separator by a zero key.
#[test]
fn full_pinyin_skips_a_consumed_separator_column() {
    let (context, mut inst) = pinyin_instance();
    assert_eq!(
        context.bind_instance(&mut inst).parse_full_more("ni'hao"),
        Ok(6)
    );
    let hao = context
        .bind_instance(&mut inst)
        .key_at(2)
        .expect("the walk lands on `hao`");
    assert_eq!((hao.text, hao.begin, hao.end), ("hao", 3, 6));
}

// Rust contract: one-key and keyboard queries dispatch through the live scheme.
#[test]
fn one_key_probes_follow_the_live_schemes() {
    let (context, mut inst) = pinyin_instance();
    assert!(
        context
            .bind_instance(&mut inst)
            .parse_one_full_pinyin("ni", PinyinCorrections::FromOptions)
            .is_some()
    );
    assert!(
        context
            .bind_instance(&mut inst)
            .parse_one_full_pinyin("xyz", PinyinCorrections::FromOptions)
            .is_none()
    );
    let (mut zhuyin_context, mut zhuyin) = zhuyin_instance();
    let mut symbols = Vec::new();
    zhuyin_context
        .session(&mut zhuyin)
        .in_keyboard(b's', &mut symbols);
    assert!(!symbols.is_empty());
    assert!(
        zhuyin_context
            .bind_instance(&mut zhuyin)
            .parse_one_zhuyin("su3", ChewingCorrections::FromOptions)
            .is_some()
    );
    assert!(
        zhuyin_context
            .bind_instance(&mut zhuyin)
            .parse_one_zhuyin("", ChewingCorrections::FromOptions)
            .is_none()
    );
}

mod native {

    use crate::editor::PINYIN_DEFAULT_OPTION_WORD;
    #[cfg(feature = "tkrzw")]
    use crate::editor::tests::test_fixture::native_fixture::*;
    use crate::editor::tests::test_fixture::*;
    use crate::input::OptionBits;
    use crate::input::corrections::ChewingCorrections;

    // 074a2219 phonetic_key_matrix.cpp:30–84 consumes separator columns.
    #[test]
    fn an_apostrophe_only_parse_matches_the_pin() {
        let (context, mut instance) = pinyin_instance();
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("'"),
            Ok(1)
        );
        assert_eq!(context.read_instance(&instance).parsed_input_length(), 1);
    }

    // Rust contract: parsed_input_length stores the parse result until reparse or reset.
    #[test]
    fn parsed_input_length_stores_the_parse_result_and_clears_on_reset() {
        let (context, mut instance) = pinyin_instance();
        assert_eq!(context.read_instance(&instance).parsed_input_length(), 0);
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihao"),
            Ok(5)
        );
        assert_eq!(context.read_instance(&instance).parsed_input_length(), 5);
        let first = native_window(&context, &mut instance, 0)
            .first()
            .unwrap()
            .text()
            .as_str()
            .unwrap()
            .to_owned();
        let row = published(&context, &mut instance, 0, &first);
        assert_ne!(
            choose(&context, &mut instance, &row),
            crate::editor::engine::Selection::Refused
        );
        assert_eq!(context.read_instance(&instance).parsed_input_length(), 5);
        let consumed = context
            .bind_instance(&mut instance)
            .parse_full_more("nihaoXYZ")
            .unwrap();
        assert_eq!(
            context.read_instance(&instance).parsed_input_length(),
            consumed
        );
        context.bind_instance(&mut instance).full_reset();
        assert_eq!(context.read_instance(&instance).parsed_input_length(), 0);
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more(""),
            Ok(0)
        );
        assert_eq!(context.read_instance(&instance).parsed_input_length(), 0);
    }

    // Rust contract: the chewing correction policy masks only correction bits.
    #[test]
    fn the_seam_strips_only_the_zhuyin_corrections() {
        let mut context = open_context(PINYIN_DEFAULT_OPTION_WORD);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        for (word, text, expected) in [
            (0x18a | 0x20, "su", 2),
            (0x18a | 0x20, "su3", 3),
            (0x18a | 0x40, "su", 2),
        ] {
            context.set_options(OptionBits::from_bits_retain(word));
            assert_eq!(
                context
                    .bind_instance(&mut instance)
                    .parse_chewing_more(text, ChewingCorrections::Masked),
                Ok(expected)
            );
        }
    }

    fn texts<F: crate::editor::flavor::Flavor>(
        context: &crate::editor::Context<F>,
        instance: &mut crate::editor::Instance<F>,
    ) -> Vec<String> {
        native_window(context, instance, 0)
            .iter()
            .map(|row| row.text().as_str().unwrap().to_owned())
            .collect()
    }

    // Rust contract: the chewing path builds an exact-key session.
    #[test]
    fn zhuyin_keys_are_not_resegmented_by_the_pinyin_inventory() {
        let mut context = open_context(PINYIN_DEFAULT_OPTION_WORD);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_chewing_more("vu0", ChewingCorrections::Masked),
            Ok(3)
        );
        let zhuyin = texts(&context, &mut instance);
        for text in ["现", "先"] {
            assert!(zhuyin.iter().any(|row| row == text));
        }
        for text in ["西安", "锡安", "西岸"] {
            assert!(!zhuyin.iter().any(|row| row == text));
        }
        context.set_options(OptionBits::from_bits_retain(0x188));
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("xian"),
            Ok(4)
        );
        assert!(
            texts(&context, &mut instance)
                .iter()
                .any(|row| row == "西安")
        );
    }

    // Rust contract: an exact chewing key keeps its original segmentation.
    #[test]
    fn zhuyin_only_spellings_do_not_fall_back_to_shorter_pinyin_keys() {
        let (context, mut instance) = pinyin_instance();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_chewing_more("2p", ChewingCorrections::Masked),
            Ok(2)
        );
        assert!(
            texts(&context, &mut instance)
                .iter()
                .all(|row| row != "的" && row != "得")
        );
    }

    // Rust contract: parse_full_more forwards live options to the parser and split matrix.
    #[test]
    fn option_gating_jv_zon_and_divided_table() {
        let mut context = open_context(PINYIN_DEFAULT_OPTION_WORD);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        context.set_options(OptionBits::empty());
        for text in ["jv", "zon"] {
            assert_eq!(
                context.bind_instance(&mut instance).parse_full_more(text),
                Ok(0)
            );
            assert!(!context.read_instance(&instance).mode_has_keys());
            assert!(texts(&context, &mut instance).is_empty());
            context.bind_instance(&mut instance).full_reset();
        }
        for (options, offered) in [(0x8, false), (0x88, true)] {
            context.set_options(OptionBits::from_bits_retain(options));
            assert_eq!(
                context.bind_instance(&mut instance).parse_full_more("xian"),
                Ok(4)
            );
            assert_eq!(
                texts(&context, &mut instance)
                    .iter()
                    .any(|row| row == "西安"),
                offered
            );
            context.bind_instance(&mut instance).full_reset();
        }
    }

    // Rust contract: exact Bopomofo keys drive sentence lookup.
    #[test]
    fn the_zhuyin_pipeline_guesses_a_sentence_from_bopomofo_keys() {
        let (context, mut instance) = pinyin_instance();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_chewing_more("vu0", ChewingCorrections::Masked),
            Ok(3)
        );
        assert!(guess(&context, &mut instance));
        assert!(!sentence(&context, &instance, 0).unwrap().is_empty());
    }

    // Register row 122: the full-pinyin guess uses its parse-time matrix.
    #[cfg(feature = "tkrzw")]
    #[test]
    fn the_resplit_xian_window_lists_single_syllables_only() {
        let user = TempUserDir::new("resplit-xian");
        let mut context = native_context::<crate::editor::Zhuyin>(
            &contract_data::contract_data_dir(),
            &user.path,
        );
        context.set_options(OptionBits::from_bits_retain(0x18a));
        let mut instance = native_instance(&context);
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more_zhuyin("xian"),
            Ok(4)
        );
        let rows = texts(&context, &mut instance);
        assert_eq!(rows[..3], ["县", "见", "线"]);
        for split in ["西安", "西岸", "锡安"] {
            assert!(!rows.iter().any(|row| row == split));
        }
    }
}
