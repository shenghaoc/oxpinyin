//! The fault classification of the cursor and lookup laws, and the
//! candidate-lookup offset of both facades.

use crate::editor::engine::Law;

use crate::editor::tests::test_fixture::{open_context, pinyin_instance, zhuyin_instance};
use crate::input::corrections::ChewingCorrections;

// 074a2219 pinyin.cpp:2226 and zhuyin.cpp:1441–1456 differ at the reserved column.
#[rstest::rstest]
#[case::pinyin(Law::Pinyin, 2, 6)]
#[case::zhuyin(Law::Zhuyin, 3, 7)]
#[should_panic(expected = "the pin asserts at phonetic_key_matrix.h:103")]
fn candidate_offset_at_the_reserved_column(
    #[case] law: Law,
    #[case] interior: usize,
    #[case] columns: usize,
) {
    match law {
        Law::Zhuyin => reserved_column::<crate::editor::Zhuyin>(interior, columns),
        Law::Pinyin => reserved_column::<crate::editor::Pinyin>(interior, columns),
    }
}

fn reserved_column<F: crate::editor::flavor::Flavor>(interior: usize, columns: usize) {
    let law = F::LAW;
    let context = crate::editor::tests::test_fixture::open_context::<F>(F::DEFAULT_OPTIONS);
    let mut instance = crate::editor::Instance::<F>::default();
    let mut view = context.bind_instance(&mut instance);
    let consumed = if law == Law::Zhuyin {
        view.parse_chewing_more("su3cl3", ChewingCorrections::FromOptions)
    } else {
        view.parse_full_more("nihao")
    };
    assert_eq!(consumed, Ok(columns - 1));
    let read = context.read_instance(&instance);
    assert_eq!(read.pin_matrix_columns(), columns);
    assert_eq!(read.candidate_lookup_column(interior, law), interior);
    if law == Law::Pinyin {
        assert_eq!(read.candidate_lookup_column(columns, law), 5);
    }
    let _ = read.candidate_lookup_column(columns + 1, law);
}

// Basis: pinyin.cpp:2226 at 074a2219 ignores the answer of _check_offset.
#[test]
fn a_pinyin_candidate_offset_after_an_apostrophe_is_the_given_column() {
    let (context, mut inst) = pinyin_instance();
    let mut view = context.bind_instance(&mut inst);
    assert_eq!(view.parse_full_more("ni'hao"), Ok(6));
    assert_eq!(view.candidate_lookup_column(3, Law::Pinyin), 3);
}

// Rust contract: an empty matrix only admits candidate offset zero.
#[test]
#[should_panic(expected = "the pin asserts at phonetic_key_matrix.h:103")]
fn an_empty_matrix_asserts_on_a_candidate_offset_past_column_zero() {
    let (context, mut inst) = pinyin_instance();
    let read = context.bind_instance(&mut inst);
    assert_eq!(read.pin_matrix_columns(), 0);
    let _ = read.candidate_lookup_column(1, Law::Pinyin);
}

// From the facade-orchestration laws (see instance/tests.rs).
// Register row 122 distinguishes a typed separator from a syllable key.
#[test]
fn abi_key_at_a_separator_reads_the_zero_key_only_for_zhuyin() {
    let context = open_context(crate::input::OptionBits::from_bits_retain(0x18a));
    let mut inst = crate::editor::Instance::<crate::editor::Pinyin>::default();
    assert_eq!(
        context.bind_instance(&mut inst).parse_full_more("'ni'hao"),
        Ok(7)
    );
    let mut packed = |law| {
        context
            .bind_instance(&mut inst)
            .abi_key_at(3, law)
            .expect("no zero-column fault")
            .packed
    };
    assert_eq!(packed(Law::Zhuyin).to_le_bytes(), [0x00, 0x00]);
    assert_eq!(packed(Law::Pinyin).to_le_bytes(), [0x86, 0x02]);
}

/// A session over `'ni'hao`: a leading separator, the key `ni` at 1, a
/// separator at 3, the key `hao` at 4 and the reserved column at 7.
fn separated_nihao() -> (
    crate::editor::Context<crate::editor::Pinyin>,
    crate::editor::Instance<crate::editor::Pinyin>,
) {
    let mut context = open_context(crate::input::OptionBits::from_bits_retain(0x18a));
    let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
    let mut session = context.session(&mut instance);
    assert_eq!(session.column_count(), 0, "no parse, no column");
    assert_eq!(session.column_keys(crate::input::Column::new(0)).len(), 0);
    assert_eq!(
        session.parse(crate::editor::PinyinInputMode::FullPinyin, b"'ni'hao"),
        Ok(7)
    );
    (context, instance)
}

// 074a2219 phonetic_key_matrix.cpp:34-75 sizes the matrix and places the
// keys, then a zero key at each separator after the first key and at the
// reserved column.
#[test]
fn column_keys_list_every_key_of_a_column_and_nothing_past_the_matrix() {
    use crate::editor::KeySpan;
    use crate::input::{Column, InputPos, PhoneticKey};
    let (mut context, mut instance) = separated_nihao();
    let session = context.session(&mut instance);
    assert_eq!(session.column_count(), 8);
    let keys = |column| session.column_keys(Column::new(column)).collect::<Vec<_>>();
    let zero = |begin| KeySpan {
        key: PhoneticKey::default(),
        begin: InputPos::new(begin),
        end: InputPos::new(begin + 1),
    };
    assert_eq!(keys(0), [], "a leading separator holds no zero key");
    let ni = keys(1);
    assert!(!ni.is_empty());
    assert!(ni.iter().all(|key| key.key != PhoneticKey::default()
        && key.begin == InputPos::new(1)
        && key.end == InputPos::new(3)));
    assert_eq!(keys(2), [], "no key starts inside a key");
    assert_eq!(keys(3), [zero(3)], "a lone zero key");
    assert!(
        keys(4)
            .iter()
            .any(|key| key.key != PhoneticKey::default() && key.end == InputPos::new(7))
    );
    assert_eq!(keys(7), [zero(7)], "the reserved column");
    assert_eq!(keys(8), [], "past the matrix");
    assert_eq!(keys(usize::MAX), []);
    assert!(
        (0..8)
            .flat_map(keys)
            .all(|key| key.key.middle != 0 || key.key.final_ != 0 || key.key.tone == 0),
        "no toned initial-only key"
    );
    // `key_at` answers the first key of a column, with two differences: the
    // libpinyin getter skips a column whose only key is a separator's zero key
    // (074a2219 pinyin.cpp:2903-2918, :2934), and answers nothing at the
    // reserved column (:2927).
    assert_eq!(session.key_at(Column::new(4)), keys(4).first().copied());
    assert_eq!(session.key_at(Column::new(3)), keys(4).first().copied());
    assert_eq!(session.key_at(Column::new(7)), None);
    assert_eq!(session.key_at(Column::new(0)), None, "an empty column");
}

// 074a2219 pinyin.cpp:2908-2918: the skip stops at the reserved column and
// reads its zero key.
#[test]
fn key_at_a_trailing_separator_reads_the_reserved_zero_key() {
    use crate::input::{Column, PhoneticKey};
    let mut context = open_context(crate::input::OptionBits::from_bits_retain(0x18a));
    let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
    let mut session = context.session(&mut instance);
    assert_eq!(
        session.parse(crate::editor::PinyinInputMode::FullPinyin, b"ni'"),
        Ok(3)
    );
    assert_eq!(session.column_count(), 4);
    let separator: Vec<_> = session.column_keys(Column::new(2)).collect();
    assert!(matches!(separator[..], [only] if only.key == PhoneticKey::default()));
    let reserved = session.column_keys(Column::new(3)).next();
    assert_eq!(session.key_at(Column::new(2)), reserved);
    assert_eq!(session.key_at(Column::new(3)), None);
}

// 074a2219 pinyin.cpp:3067: a column after a lone zero key is where the
// right move asserts, as `column_keys` shows.
#[test]
#[should_panic(expected = "the pin asserts at pinyin.cpp:3067")]
fn the_right_move_asserts_after_the_lone_zero_key_column_keys_shows() {
    let (mut context, mut instance) = separated_nihao();
    let session = context.session(&mut instance);
    let before: Vec<_> = session.column_keys(crate::input::Column::new(3)).collect();
    assert!(matches!(before[..], [only] if only.key == crate::input::PhoneticKey::default()));
    let _ = session.right_offset(crate::input::Column::new(4));
}

// Rust contract: cursor movement follows the active parse spans.
#[test]
fn cursor_laws_step_by_key_in_both_modes() {
    let (context, mut inst) = pinyin_instance();
    assert_eq!(
        context.bind_instance(&mut inst).parse_full_more("nihao"),
        Ok(5)
    );
    assert_eq!(context.bind_instance(&mut inst).lookup_offset(0), 0);
    assert_eq!(
        context
            .bind_instance(&mut inst)
            .abi_left_offset(2, Law::Pinyin),
        0
    );
    assert_eq!(context.bind_instance(&mut inst).right_offset(0), Some(2));

    let (zhuyin_context, mut zhuyin) = zhuyin_instance();
    assert_eq!(
        zhuyin_context
            .bind_instance(&mut zhuyin)
            .parse_chewing_more("su3cl3", ChewingCorrections::FromOptions),
        Ok(6)
    );
    let read = zhuyin_context.bind_instance(&mut zhuyin);
    let source = read.span_source().expect("a zhuyin parse is active");
    let spans: Vec<_> = source
        .spans
        .iter()
        .map(|key| (key.begin, key.end))
        .collect();
    assert_eq!(spans, [(0, 3), (3, 6)]);
    assert!(!source.separators, "zhuyin holds no zero-key columns");
    assert_eq!(
        zhuyin_context
            .bind_instance(&mut zhuyin)
            .abi_left_offset(3, Law::Pinyin),
        0
    );
    assert_eq!(
        zhuyin_context.bind_instance(&mut zhuyin).right_offset(0),
        Some(3)
    );
    let ni = zhuyin_context
        .bind_instance(&mut zhuyin)
        .key_at(0)
        .expect("first key");
    assert_eq!((ni.text, ni.tone, ni.begin, ni.end), ("ni", 3, 0, 3));
}

mod native {
    use crate::dictionary::user::DictionaryLaw;
    use crate::editor::engine::CandidateKind;
    use crate::editor::tests::test_fixture::{native_fixture::*, *};
    use crate::editor::{Context, Instance, Pinyin};
    use crate::input::OptionBits;
    use crate::input::corrections::ChewingCorrections;

    fn luoma_xian() -> (Context<Pinyin>, Instance<Pinyin>) {
        let mut context = open_context(crate::editor::PINYIN_DEFAULT_OPTION_WORD);
        context.set_options(OptionBits::from_bits_retain(0x88));
        context.set_full_scheme(crate::input::parser::FullPinyinScheme::try_from(2).unwrap());
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("sian"),
            Ok(4)
        );
        (context, instance)
    }

    // 074a2219 pinyin.cpp:3138–3191 and zhuyin.cpp:2117 walk the character spans.
    #[rstest::rstest]
    #[case::double(DictionaryLaw::Pinyin, 7, "long", "ns", 2, 1, true)]
    #[case::chewing(DictionaryLaw::Pinyin, 7, "long", "sj/", 3, 1, false)]
    #[case::zhuyin(DictionaryLaw::Zhuyin, 5, "ㄌㄨㄥ", "sj/", 2, 0, false)]
    fn the_character_offset_reads_the_fuzzy_alternative(
        #[case] law: DictionaryLaw,
        #[case] library: u8,
        #[case] reading: &str,
        #[case] input: &str,
        #[case] offset: usize,
        #[case] expected: usize,
        #[case] double: bool,
    ) {
        match law {
            DictionaryLaw::Pinyin => {
                the_character_offset_reads_the_fuzzy_alternative_under::<crate::editor::Pinyin>(
                    library,
                    reading,
                    input,
                    offset,
                    expected,
                    double,
                    |context| {
                        context.set_double_scheme(
                            crate::input::parser::DoublePinyinScheme::try_from(2).unwrap(),
                        );
                    },
                )
            }
            DictionaryLaw::Zhuyin => the_character_offset_reads_the_fuzzy_alternative_under::<
                crate::editor::Zhuyin,
            >(
                library, reading, input, offset, expected, double, |_| ()
            ),
        }
    }

    fn the_character_offset_reads_the_fuzzy_alternative_under<F: crate::editor::flavor::Flavor>(
        library: u8,
        reading: &str,
        input: &str,
        offset: usize,
        expected: usize,
        double: bool,
        set_double_scheme: impl FnOnce(&mut crate::editor::Context<F>),
    ) {
        let law = F::DICTIONARY_LAW;
        let user = TempUserDir::new("char-offset-fuzzy");
        let mut context = native_context::<F>(&system_dir(), &user.path);
        assert_eq!(
            import_native(&mut context, library, &[("弄", reading, 1)]),
            [true]
        );
        context.set_options(OptionBits::from_bits_retain(0x8 | 1 << 15));
        set_double_scheme(&mut context);
        context.set_zhuyin_scheme(crate::input::parser::ZhuyinScheme::try_from(1).unwrap());
        let mut instance = native_instance(&context);
        let consumed = if double {
            context
                .bind_instance(&mut instance)
                .parse_double_more(input)
        } else {
            context.bind_instance(&mut instance).parse_chewing_more(
                input,
                if law == DictionaryLaw::Pinyin {
                    ChewingCorrections::Masked
                } else {
                    ChewingCorrections::FromOptions
                },
            )
        };
        assert_eq!(consumed, Ok(input.len()));
        assert_eq!(
            context.read_instance(&instance).character_offset(
                &"弄".into(),
                offset,
                if law == DictionaryLaw::Zhuyin {
                    crate::editor::engine::Law::Zhuyin
                } else {
                    crate::editor::engine::Law::Pinyin
                },
            ),
            crate::editor::engine::CharacterOffset::Found(expected)
        );
    }

    // Register row 122 retains divided columns in the original input coordinates.
    #[test]
    fn cursor_getters_read_the_divided_column() {
        let (context, instance) = luoma_xian();
        assert_eq!(
            context
                .read_instance(&instance)
                .abi_left_offset(4, crate::editor::engine::Law::Pinyin),
            2
        );

        assert_eq!(context.read_instance(&instance).right_offset(2), Some(4));

        assert_eq!(context.read_instance(&instance).lookup_offset(2), 2);

        let key = context
            .read_instance(&instance)
            .abi_key_at(2, crate::editor::engine::Law::Pinyin)
            .unwrap();
        assert_eq!((key.begin, key.end), (2, 4));
    }

    // Register row 122 preserves resplit keys on both parse paths.
    #[rstest::rstest]
    fn a_resplit_key_pair_spells_a_phrase_on_the_session_and_index_paths(
        #[values(1, 2)] scheme: i32,
    ) {
        let user = TempUserDir::new("resplit-scheme");
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        assert_eq!(
            import_native(&mut context, 7, &[("方案", "fang'an", 1)]),
            [true]
        );
        context.set_options(OptionBits::from_bits_retain(0x108));
        context.set_full_scheme(crate::input::parser::FullPinyinScheme::try_from(scheme).unwrap());
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("fangan"),
            Ok(6)
        );
        assert!(
            native_window(&context, &mut instance, 0)
                .iter()
                .any(|row| row.text().as_str() == Some("方案"))
        );
    }

    // 074a2219 phonetic_lookup.cpp:88–115 clears the forcing at its stored start.
    #[rstest::rstest]
    #[case::hanyu_guess_at_the_key(1, "ni'hao", 3, [false, true])]
    #[case::luoma_guess_at_the_separator(2, "ni'hao", 2, [true, true])]
    fn a_guess_start_is_the_forcings_start_across_a_separator(
        #[case] scheme: i32,
        #[case] input: &str,
        #[case] offset: usize,
        #[case] cleared: [bool; 2],
    ) {
        for (probe, expected) in [2, 3].into_iter().zip(cleared) {
            let (mut context, mut instance) = pinyin_instance();
            context
                .set_full_scheme(crate::input::parser::FullPinyinScheme::try_from(scheme).unwrap());
            assert_eq!(
                context.bind_instance(&mut instance).parse_full_more(input),
                Ok(6)
            );
            let row = published(&context, &mut instance, offset, "好");
            assert_eq!(row.end, 6);
            assert_ne!(
                choose(&context, &mut instance, &row),
                crate::editor::engine::Selection::Refused
            );
            assert_eq!(
                context.bind_instance(&mut instance).clear_constraint(probe),
                expected
            );
        }
    }

    fn divided_window(scheme: i32, input: &str) -> Vec<String> {
        let user = TempUserDir::new("divided-window");
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        assert_eq!(import_native(&mut context, 7, &[("安", "an", 1)]), [true]);
        context.set_options(OptionBits::from_bits_retain(0x88));
        context.set_full_scheme(crate::input::parser::FullPinyinScheme::try_from(scheme).unwrap());
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more(input),
            Ok(4)
        );
        native_window(&context, &mut instance, 2)
            .iter()
            .map(|row| row.text().as_str().unwrap().to_owned())
            .collect()
    }
    // Register row 122 allows lookup inside a divided Luoma key.
    #[test]
    fn a_guess_at_a_divided_column_inside_a_luoma_key_searches_it() {
        let hanyu = divided_window(1, "xian");
        assert!(hanyu.iter().any(|text| text == "安"));
        assert_eq!(divided_window(2, "sian"), hanyu);
    }

    // Rust contract: double-pinyin lookup distinguishes mid-key input offsets.
    #[test]
    fn a_double_pinyin_lookup_identifies_mid_key_columns() {
        let (mut context, mut instance) = pinyin_instance();
        context.set_double_scheme(crate::input::parser::DoublePinyinScheme::try_from(2).unwrap());
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_double_more("nihk"),
            Ok(4)
        );
        assert!(guess(&context, &mut instance));
        for offset in [0, 2] {
            assert!(!crate::editor::offsets::double_offset_is_mid_key(
                context.read_instance(&instance).double_parse().unwrap(),
                offset
            ));
            assert!(
                native_window(&context, &mut instance, offset)
                    .iter()
                    .any(|row| row.kind() == CandidateKind::Phrase)
            );
        }
        for offset in [1, 3] {
            assert!(crate::editor::offsets::double_offset_is_mid_key(
                context.read_instance(&instance).double_parse().unwrap(),
                offset
            ));
        }
    }
}
