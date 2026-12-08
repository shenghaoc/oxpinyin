//! The facade-orchestration laws both C-ABI facades rely on, driven over
//! the committed `fixtures/w3` mini set: the parse-continuation rule a
//! re-parse applies, the lookup-offset validation per parse mode, the
//! key-at and cursor laws, and the reset shapes.
//!
//! Fixture selection follows the compiled backend. Initialization succeeds
//! even after a failed system attach, so it cannot identify a file format.

use crate::input::corrections::ChewingCorrections;

use crate::editor::tests::test_fixture::{pinyin_instance, zhuyin_instance};

// Rust contract: a new instance has no active composition or results.
#[test]
fn a_fresh_instance_is_empty_and_answers_nothing() {
    let (mut context, mut inst) = pinyin_instance();
    assert_eq!(context.bind_instance(&mut inst).parsed_len, 0);
    assert!(!context.bind_instance(&mut inst).session.is_composing());
    assert!(context.bind_instance(&mut inst).key_at(0).is_none());
    assert!(
        !context.train(&inst, 0).expect("fresh train"),
        "no user store and no selection: train refuses"
    );
}

// Rust contract: offset validation uses the active parse length.
#[test]
fn lookup_offset_validation_follows_the_active_mode() {
    let (context, mut inst) = pinyin_instance();
    assert_eq!(
        context.bind_instance(&mut inst).parse_full_more("nihao"),
        Ok(5)
    );
    assert_eq!(
        context.bind_instance(&mut inst).validate_lookup_offset(0),
        0
    );
    assert_eq!(
        context.bind_instance(&mut inst).validate_lookup_offset(5),
        5
    );
    assert_eq!(
        crate::util::tests::pin_site_of(|| context
            .bind_instance(&mut inst)
            .validate_lookup_offset(6)),
        Err("phonetic_key_matrix.h:103".to_owned()),
        "past one-past-end"
    );

    let (zhuyin_context, mut zhuyin) = zhuyin_instance();
    assert_eq!(
        zhuyin_context
            .bind_instance(&mut zhuyin)
            .parse_chewing_more("su3cl3", ChewingCorrections::FromOptions),
        Ok(6)
    );
    assert_eq!(
        zhuyin_context
            .bind_instance(&mut zhuyin)
            .validate_lookup_offset(3),
        3
    );
    assert_eq!(
        zhuyin_context
            .bind_instance(&mut zhuyin)
            .validate_lookup_offset(6),
        6
    );
    assert_eq!(
        crate::util::tests::pin_site_of(|| zhuyin_context
            .bind_instance(&mut zhuyin)
            .validate_lookup_offset(7)),
        Err("phonetic_key_matrix.h:103".to_owned())
    );
}

// Rust contract: begin_parse keeps related buffers in the composition and restarts on divergence.
#[rstest::rstest]
#[case::related("ni", &["nihao", "niha"], false)]
#[case::divergent("nihao", &["women"], true)]
fn reparse_updates_the_active_composition(
    #[case] initial: &str,
    #[case] edits: &[&str],
    #[case] restarted: bool,
) {
    let (context, mut instance) = pinyin_instance();
    let mut view = context.bind_instance(&mut instance);
    assert_eq!(view.parse_full_more(initial), Ok(initial.len()));
    for &input in edits {
        view.begin_parse();
        assert_eq!(view.parse_full_more(input), Ok(input.len()));
        assert_eq!(view.parsed_len, input.len());
        if restarted {
            assert_eq!(view.session.raw_text(), input);
            assert_eq!(view.session.composition_offset(), 0);
        }
    }
}

// Rust contract: parse reset preserves the session and full reset clears it.
#[test]
fn the_parse_reset_keeps_the_session_and_the_full_reset_clears_it() {
    let (context, mut inst) = pinyin_instance();
    assert_eq!(
        context.bind_instance(&mut inst).parse_full_more("nihao"),
        Ok(5)
    );
    context.bind_instance(&mut inst).reset_parse_state();
    assert_eq!(context.bind_instance(&mut inst).parsed_len, 0);
    assert!(context.bind_instance(&mut inst).session.is_composing());
    assert_eq!(context.bind_instance(&mut inst).session.raw_text(), "nihao");
    assert_eq!(
        context.bind_instance(&mut inst).parse_full_more("nihao"),
        Ok(5)
    );
    context.bind_instance(&mut inst).full_reset();
    assert_eq!(context.bind_instance(&mut inst).parsed_len, 0);
    assert!(!context.bind_instance(&mut inst).session.is_composing());
    assert!(context.bind_instance(&mut inst).phrase_result.is_empty());
}

mod native {
    use crate::dictionary::user::DictionaryLaw;
    use crate::editor::engine::{CandidateKind, Selection};
    use crate::editor::tests::test_fixture::{native_fixture::*, *};
    use crate::editor::{Context, Instance, Pinyin};
    use crate::input::OptionBits;
    use crate::input::corrections::ChewingCorrections;

    // Register row 122 gives a leading separator an empty first column.
    #[rstest::rstest]
    #[case::pinyin_luoma(DictionaryLaw::Pinyin, 2)]
    #[case::zhuyin_hanyu(DictionaryLaw::Zhuyin, 1)]
    fn a_leading_separator_guess_has_no_sentence(#[case] law: DictionaryLaw, #[case] scheme: i32) {
        match law {
            DictionaryLaw::Pinyin => {
                a_leading_separator_guess_has_no_sentence_under::<crate::editor::Pinyin>(scheme)
            }
            DictionaryLaw::Zhuyin => {
                a_leading_separator_guess_has_no_sentence_under::<crate::editor::Zhuyin>(scheme)
            }
        }
    }

    fn a_leading_separator_guess_has_no_sentence_under<F: crate::editor::flavor::Flavor>(
        scheme: i32,
    ) {
        let law = F::DICTIONARY_LAW;
        let user = TempUserDir::new("separator-sentence");
        let mut context = native_context::<F>(&system_dir(), &user.path);
        context.set_options(OptionBits::from_bits_retain(0x18a));
        context.set_full_scheme(crate::input::parser::FullPinyinScheme::try_from(scheme).unwrap());
        let mut instance = native_instance(&context);
        let consumed = if law == DictionaryLaw::Pinyin {
            context.bind_instance(&mut instance).parse_full_more("'ni")
        } else {
            context
                .bind_instance(&mut instance)
                .parse_full_more_zhuyin("'ni")
        };
        assert_eq!(consumed, Ok(3));
        assert_eq!(context.read_instance(&instance).parsed_input_length(), 3);
        assert!(guess(&context, &mut instance));
        assert_eq!(sentence(&context, &instance, 0), None);
    }

    // 074a2219 pinyin.cpp:2582–2588 constrains the selected row span.
    #[test]
    fn a_repeat_choose_of_an_accepted_row_forces_its_own_span_again() {
        let start = |tag| {
            let user = TempUserDir::new(tag);
            let context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
            let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
            assert_eq!(
                context
                    .bind_instance(&mut instance)
                    .parse_full_more("nihao"),
                Ok(5)
            );
            let row = published(&context, &mut instance, 0, "你");
            assert_eq!(row.end, 2);
            assert_ne!(choose(&context, &mut instance, &row), Selection::Refused);
            (user, context, instance, row)
        };
        let (_once_dir, mut once_context, mut once, _) = start("repeat-choose-once");
        let (_twice_dir, mut twice_context, mut twice, row) = start("repeat-choose-twice");
        assert_ne!(choose(&twice_context, &mut twice, &row), Selection::Refused);
        let selected = |context: &Context<Pinyin>, instance: &Instance<Pinyin>| {
            context
                .read_instance(instance)
                .session
                .selected_tokens()
                .to_vec()
        };
        assert_eq!(selected(&twice_context, &twice), [0x0100_1225]);
        assert_eq!(
            selected(&once_context, &once),
            selected(&twice_context, &twice)
        );
        assert!(guess(&once_context, &mut once));
        assert!(guess(&twice_context, &mut twice));
        assert_eq!(sentence(&once_context, &once, 0).as_deref(), Some("你好"));
        assert_eq!(sentence(&twice_context, &twice, 0).as_deref(), Some("你好"));
        let tokens: Vec<u32> = ["你", "好", "号"]
            .into_iter()
            .flat_map(|text| tokens(&twice_context, text))
            .collect();
        let counts = |context: &Context<Pinyin>| {
            tokens
                .iter()
                .map(|&token| unigram(context, token))
                .collect::<Vec<_>>()
        };
        let before = counts(&once_context);
        assert_eq!(before, counts(&twice_context));
        assert!(once_context.train(&once, 0).unwrap());
        assert!(twice_context.train(&twice, 0).unwrap());
        assert_ne!(counts(&once_context), before);
        assert_eq!(counts(&once_context), counts(&twice_context));
    }

    // 074a2219 pinyin.cpp:2582–2588 retains a forced phrase for the next lookup.
    #[test]
    fn a_new_sentence_lookup_trains_a_forcing() {
        let user = TempUserDir::new("train-restep");
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("zhongguo"),
            Ok(8)
        );
        assert!(guess(&context, &mut instance));
        let window = native_window(&context, &mut instance, 0);
        let text = window
            .iter()
            .rfind(|row| row.kind() == CandidateKind::Phrase && row.token().is_some())
            .unwrap()
            .text()
            .as_str()
            .unwrap()
            .to_owned();
        let row = published(&context, &mut instance, 0, &text);
        assert_ne!(choose(&context, &mut instance, &row), Selection::Refused);
        assert!(guess(&context, &mut instance));
        assert!(context.train(&instance, 0).unwrap());
    }

    // Rust contract: a committed composition reparses against its active store.
    #[test]
    fn a_selection_committed_composition_reparses_with_its_store() {
        let (context, mut instance) = pinyin_instance();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihao"),
            Ok(5)
        );
        let row = published(&context, &mut instance, 0, "你好");
        assert_eq!(row.end, 5);
        assert_eq!(choose(&context, &mut instance, &row), Selection::Completed);
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihaoshijie"),
            Ok(11)
        );
        assert!(context.bind_instance(&mut instance).clear_constraint(0));
        assert!(!context.bind_instance(&mut instance).clear_constraint(0));
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihaoshijie"),
            Ok(11)
        );
        assert!(
            native_window(&context, &mut instance, 0)
                .iter()
                .any(|row| row.text().as_str() == Some("你"))
        );
    }

    // 074a2219 pinyin.cpp:1497–1525 leaves the previous guess on reparse.
    #[test]
    fn a_reparse_keeps_the_stale_nbest_result_until_the_next_guess() {
        let (context, mut instance) = pinyin_instance();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihao"),
            Ok(5)
        );
        assert!(guess(&context, &mut instance));
        assert_eq!(sentence(&context, &instance, 0).as_deref(), Some("你好"));
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("zhongguo"),
            Ok(8)
        );
        assert_eq!(sentence(&context, &instance, 0).as_deref(), Some("你好"));
        let window = native_window(&context, &mut instance, 0);
        let row = window.first().unwrap();
        assert_eq!(
            (
                row.kind(),
                row.text().as_str(),
                crate::editor::engine::session::tests::nbest_rank(row)
            ),
            (CandidateKind::Sentence, Some("你好"), Some(0))
        );
        assert!(guess(&context, &mut instance));
        assert_eq!(sentence(&context, &instance, 0).as_deref(), Some("中国"));
    }

    // Rust contract: reparse uses the typed buffer even with an overlong stored key.
    #[test]
    fn a_reparse_after_a_guess_ignores_an_overlong_index_key() {
        let user = TempUserDir::new("overlong-reparse");
        let first = crate::input::parser::PhoneticKey::from_pinyin("ni")
            .unwrap()
            .to_packed()
            .to_le_bytes();
        craft_user_index(
            &user.path.join("user_pinyin_index.bin"),
            &[(first.to_vec(), vec![]), (first.repeat(17), vec![])],
        );
        write_user_conf(&user.path, &system_dir());
        let context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("hao"),
            Ok(3)
        );
        native_window(&context, &mut instance, 0);
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("ni"),
            Ok(2)
        );
    }

    // Rust contract: phrase getters enumerate the segmented result.
    #[test]
    fn a_sentence_is_handed_out_phrase_by_phrase() {
        let (context, mut instance) = pinyin_instance();
        assert!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihaonihao")
                .is_ok_and(|consumed| consumed > 0)
        );
        assert!(guess(&context, &mut instance));
        let view = context.read_instance(&instance);
        let phrases = view
            .sentence_phrases(0)
            .unwrap()
            .map(|part| part.text())
            .collect::<Option<Vec<_>>>()
            .unwrap();
        assert!(phrases.len() > 1);
        let joined: String = phrases.iter().filter_map(|part| part.as_str()).collect();
        assert_eq!(
            Some(joined.as_str()),
            view.session.sentence_text(0).unwrap().as_str()
        );
        assert!(!joined.is_empty());
    }

    // Rust contract: the parsed length and matrix length describe the stored parse.
    #[test]
    fn the_length_getters_answer_the_stored_parse_length() {
        let mut context = open_context(crate::editor::PINYIN_DEFAULT_OPTION_WORD);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        let lengths = |context: &Context<Pinyin>, instance: &Instance<Pinyin>| {
            let view = context.read_instance(instance);
            (view.pin_parsed_len(), view.pin_matrix_columns())
        };
        context.set_options(OptionBits::PINYIN_INCOMPLETE);
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("nih"),
            Ok(3)
        );
        assert_eq!(lengths(&context, &instance), (3, 4));
        context.set_options(OptionBits::empty());
        native_window(&context, &mut instance, 0);
        assert_eq!(lengths(&context, &instance), (3, 4));
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("nih"),
            Ok(2)
        );
        assert_eq!(lengths(&context, &instance), (2, 3));
        context.bind_instance(&mut instance).full_reset();
        assert_eq!(lengths(&context, &instance), (0, 0));
    }

    // Rust contract: a guess reads options captured in the parse matrix.
    #[test]
    fn a_guess_after_an_option_change_reads_the_parse_time_matrix() {
        let mut context = open_context(crate::editor::PINYIN_DEFAULT_OPTION_WORD);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        context.set_options(OptionBits::PINYIN_INCOMPLETE);
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("nih"),
            Ok(3)
        );
        assert!(guess(&context, &mut instance));
        let parsed = sentence(&context, &instance, 0).unwrap();
        assert_eq!(parsed.chars().count(), 2);
        context.set_options(OptionBits::empty());
        native_window(&context, &mut instance, 0);
        assert_eq!(context.read_instance(&instance).parsed_input_length(), 3);
        assert!(guess(&context, &mut instance));
        assert_eq!(sentence(&context, &instance, 0), Some(parsed));
    }

    // Rust contract: a choice without a forcing leaves the full matrix available.
    #[test]
    fn a_guess_after_a_choice_without_a_forcing_decodes_the_whole_matrix() {
        let (context, mut instance) = pinyin_instance();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihaov"),
            Ok(5)
        );
        assert!(guess(&context, &mut instance));
        let decoded = sentence(&context, &instance, 0);
        let window = native_window(&context, &mut instance, 0);
        let rank = window
            .iter()
            .find_map(crate::editor::engine::session::tests::nbest_rank)
            .unwrap();
        assert_ne!(
            context.bind_instance(&mut instance).select_nbest_rank(rank),
            Selection::Refused
        );
        assert!(guess(&context, &mut instance));
        assert_eq!(sentence(&context, &instance, 0), decoded);
    }

    // Rust contract: segmentation exposes its success flag and sized result array.
    #[rstest::rstest]
    #[case::empty("", true, 0, &[(0,None)])]
    #[case::unmatched("abcd", false, 4, &[(0,Some(0)),(3,Some(0))])]
    fn segment_result(
        #[case] text: &str,
        #[case] success: bool,
        #[case] count: usize,
        #[case] tokens: &[(usize, Option<u32>)],
    ) {
        let (context, mut instance) = pinyin_instance();
        let mut view = context.bind_instance(&mut instance);
        assert_eq!(
            view.segment_phrases(&crate::dictionary::ucs4::PhraseText::from(text))
                .unwrap(),
            success
        );
        assert_eq!(view.phrase_count(), count);
        for &(index, token) in tokens {
            assert_eq!(view.phrase_token(index), token);
        }
    }
    // Rust contract: full reset clears the segmentation result.
    #[test]
    fn reset_clears_the_phrase_result() {
        let (context, mut instance) = pinyin_instance();
        let mut view = context.bind_instance(&mut instance);
        assert_eq!(view.phrase_count(), 0);
        assert!(
            view.segment_phrases(&crate::dictionary::ucs4::PhraseText::from("你好"))
                .unwrap()
        );
        assert_eq!(view.phrase_count(), 2);
        view.full_reset();
        assert_eq!(view.phrase_count(), 0);
        assert_eq!(view.phrase_token(0), None);
    }

    // Rust contract: training requires a current result.
    #[test]
    fn training_requires_a_result_and_reset_starts_new_composition() {
        let user = TempUserDir::new("train-doubling");
        let mut context = native_context::<crate::editor::Zhuyin>(&system_dir(), &user.path);
        let mut instance = native_instance(&context);
        let select = |context: &Context<crate::editor::Zhuyin>,
                      instance: &mut Instance<crate::editor::Zhuyin>,
                      index: usize| {
            assert_eq!(
                context
                    .bind_instance(instance)
                    .parse_chewing_more("su3cl3", ChewingCorrections::FromOptions),
                Ok(6)
            );
            let window = native_window(context, instance, 0);
            let text = window
                .get(index)
                .unwrap()
                .text()
                .as_str()
                .unwrap()
                .to_owned();
            let row = published(context, instance, 0, &text);
            assert_ne!(choose(context, instance, &row), Selection::Refused);
            row.token
        };
        let t1 = select(&context, &mut instance, 0);
        assert!(!context.train(&instance, 0).unwrap());
        for _ in 0..3 {
            assert!(guess(&context, &mut instance));
            assert!(context.train(&instance, 0).unwrap());
        }
        context.bind_instance(&mut instance).full_reset();
        let t2 = select(&context, &mut instance, 1);
        assert_ne!(t1, t2);
        assert!(guess(&context, &mut instance));
        assert!(context.train(&instance, 0).unwrap());
        assert_eq!(
            context
                .user_store()
                .bigram_count(crate::dictionary::vocab::SENTENCE_START, t2)
                .unwrap(),
            69
        );
        assert_eq!(
            context.runtime.user_store().bigram_count(t1, t2).unwrap(),
            0
        );
    }

    /// Chooses a normal phrase row of the offset-0 window and re-guesses,
    /// so the decoded row carries the forced token at its span.
    fn choose_a_phrase_and_reguess<F: crate::editor::flavor::Flavor>(
        context: &Context<F>,
        instance: &mut Instance<F>,
    ) {
        let text = native_window(context, instance, 0)
            .iter()
            .find(|row| row.kind() == CandidateKind::Phrase && row.token().is_some())
            .expect("a phrase row")
            .text()
            .as_str()
            .unwrap()
            .to_owned();
        let row = published(context, instance, 0, &text);
        assert_ne!(choose(context, instance, &row), Selection::Refused);
        assert!(guess(context, instance));
    }

    // 074a2219 pinyin.cpp:2684 and phonetic_key_matrix.cpp:661 specify the training assertion sites.
    #[test]
    fn the_training_check_answers_the_pins_own_aborts() {
        let user = TempUserDir::new("train-probe-true");
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihao"),
            Ok(5)
        );
        assert!(guess(&context, &mut instance));
        let session = context.session(&mut instance);
        assert!(!session.can_train(9));
        assert!(!session.has_nbest_rank(9));
        assert!(session.can_train(0));
        choose_a_phrase_and_reguess(&context, &mut instance);
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("ni"),
            Ok(2)
        );
        // The reparse keeps the results, so the index is in range: the stale
        // forcing is what the training check adds to `has_nbest_rank`.
        let session = context.session(&mut instance);
        assert!(session.has_nbest_rank(0));
        assert!(!session.can_train(0));

        let (mut fixture, mut no_user) = pinyin_instance();
        assert_eq!(
            fixture.bind_instance(&mut no_user).parse_full_more("nihao"),
            Ok(5)
        );
        assert!(guess(&fixture, &mut no_user));
        assert!(
            fixture.session(&mut no_user).can_train(9),
            "no user directory, no training"
        );
    }

    /// A session over `nihao` with the sentence and the candidates at 0
    /// guessed under `sort`, and the key of the first row of `kind`
    /// whose text is `text`, or of any text when `text` is `None`.
    fn guessed_nihao(
        tag: &str,
        sort: crate::editor::SortOptions,
        kind: crate::editor::PinyinCandidateKind,
        text: Option<&str>,
    ) -> (
        TempUserDir,
        Context<Pinyin>,
        Instance<Pinyin>,
        crate::editor::CandidateKey,
    ) {
        use crate::editor::PinyinInputMode;
        let user = TempUserDir::new(tag);
        let mut context = native_context::<Pinyin>(&system_dir(), &user.path);
        let mut instance = Instance::<Pinyin>::default();
        let mut session = context.session(&mut instance);
        assert_eq!(session.parse(PinyinInputMode::FullPinyin, b"nihao"), Ok(5));
        assert!(session.guess_sentence().unwrap());
        assert!(
            session
                .guess_candidates(crate::input::Column::new(0), sort)
                .unwrap()
        );
        let key = session
            .candidates()
            .iter()
            .find(|row| row.kind() == kind && text.is_none_or(|text| row.text() == Some(text)))
            .expect("a row of the kind")
            .key();
        (user, context, instance, key)
    }

    // 074a2219 pinyin.cpp:2515-2520 and phonetic_lookup.cpp:120-138, :203: an
    // empty-matrix guess keeps the results and shrinks the constraint array,
    // so a kept row that differs from the best one no longer fits it.
    #[test]
    #[should_panic(expected = "the pin asserts at phonetic_lookup.cpp:203")]
    fn the_nbest_check_answers_a_kept_row_that_no_longer_fits() {
        use crate::editor::{PinyinCandidateKind, PinyinInputMode};
        use crate::input::Column;
        let (_user, mut context, mut instance, _) = guessed_nihao(
            "nbest-check",
            crate::editor::SortOptions::empty(),
            PinyinCandidateKind::NbestMatch,
            None,
        );
        let mut session = context.session(&mut instance);
        assert!(session.can_choose_nbest(0));
        assert!(!session.can_choose_nbest(9) && !session.has_nbest_rank(9));
        let key = session
            .candidates()
            .iter()
            .map(crate::editor::Candidate::key)
            .find(|key| key.nbest_index > 0)
            .expect("a differing sentence row");
        assert!(session.can_choose_nbest(key.nbest_index));
        assert_eq!(session.parse(PinyinInputMode::FullPinyin, b""), Ok(0));
        assert!(!session.guess_sentence().unwrap());
        assert!(session.has_nbest_rank(key.nbest_index));
        assert!(!session.can_choose_nbest(key.nbest_index));
        let _ = session.choose_candidate(Column::new(0), key, PinyinCandidateKind::NbestMatch);
    }

    // 074a2219 pinyin.cpp:2565-2566: a guess that sorts without the sentence
    // candidate leaves the choose of a normal row asserting its offset.
    #[test]
    #[should_panic(expected = "the pin asserts at pinyin.cpp:2566")]
    fn the_sort_word_check_answers_the_offset_assert() {
        use crate::editor::PinyinCandidateKind;
        use crate::input::Column;
        let (_user, mut context, mut instance, key) = guessed_nihao(
            "sort-check",
            crate::editor::SortOptions::WITHOUT_SENTENCE_CANDIDATE,
            PinyinCandidateKind::Normal,
            None,
        );
        let mut session = context.session(&mut instance);
        assert!(session.sorts_without_sentence_candidate());
        // The word stays through a full reset, as the pin's `m_sort_option` does.
        session.full_reset();
        assert!(session.sorts_without_sentence_candidate());
        let _ = session.choose_candidate(Column::new(2), key, PinyinCandidateKind::Normal);
    }

    /// A session over `nihao` whose first forcing, 你好 over both syllables,
    /// a choose without a token has replaced, and the key of the row 你.
    /// Forcing the second sentence 你号 first keeps the normal row 你好 in the
    /// window, which the pin drops while the sentence row has its text.
    fn nihao_after_a_tokenless_choose(
        tag: &str,
    ) -> (
        TempUserDir,
        Context<Pinyin>,
        Instance<Pinyin>,
        crate::editor::CandidateKey,
    ) {
        use crate::editor::{CandidateKey, PinyinCandidateKind};
        use crate::input::Column;
        let (normal, sentence) = (PinyinCandidateKind::Normal, PinyinCandidateKind::NbestMatch);
        let (user, mut context, mut instance, other) = guessed_nihao(
            tag,
            crate::editor::SortOptions::empty(),
            sentence,
            Some("你号"),
        );
        let mut session = context.session(&mut instance);
        assert!(session.constraints_intact());
        let _ = session.choose_candidate(Column::new(0), other, sentence);
        assert!(session.guess_sentence().unwrap());
        assert!(
            session
                .guess_candidates(Column::new(0), crate::editor::SortOptions::empty())
                .unwrap()
        );
        let row = |text: &str| {
            session
                .candidates()
                .iter()
                .find(|row| row.kind() == normal && row.text() == Some(text))
                .expect("the row")
                .key()
        };
        let (whole, ni) = (row("你好"), row("你"));
        let _ = session.choose_candidate(Column::new(0), whole, normal);
        assert!(session.constraints_intact());
        let _ =
            session.choose_candidate(Column::new(0), CandidateKey { token: None, ..ni }, normal);
        (user, context, instance, ni)
    }

    // 074a2219 phonetic_lookup.cpp:61-105: a choose without a token writes a
    // zero-length head over the first forcing's start, and a later clear of
    // the rest of that forcing finds no head once a real forcing over part of
    // it is cleared.
    #[test]
    #[should_panic(expected = "the pin asserts at phonetic_lookup.cpp:88-105")]
    fn the_constraint_check_answers_a_continuation_without_its_head() {
        use crate::editor::PinyinCandidateKind;
        use crate::input::Column;
        let (_user, mut context, mut instance, _) =
            nihao_after_a_tokenless_choose("constraint-check");
        let mut session = context.session(&mut instance);
        assert!(!session.constraints_intact());
        // A full reset restores the check.
        session.full_reset();
        assert!(session.constraints_intact());

        let (_user, mut context, mut instance, ni) =
            nihao_after_a_tokenless_choose("constraint-check-assert");
        let mut session = context.session(&mut instance);
        let _ = session.choose_candidate(Column::new(0), ni, PinyinCandidateKind::Normal);
        assert!(!session.constraints_intact());
        assert!(session.clear_constraint(Column::new(0)));
        assert!(!session.constraints_intact());
        let _ = session.clear_constraint(Column::new(3));
    }

    /// The key of the sentence row `text` after a sentence guess and a candidate guess at
    /// column 0.
    fn guessed_sentence_row(
        session: &mut crate::editor::Session<'_, Pinyin>,
        text: &str,
    ) -> crate::editor::CandidateKey {
        use crate::editor::PinyinCandidateKind;
        assert!(session.guess_sentence().unwrap());
        assert!(
            session
                .guess_candidates(
                    crate::input::Column::new(0),
                    crate::editor::SortOptions::empty()
                )
                .unwrap()
        );
        session
            .candidates()
            .iter()
            .find(|row| row.kind() == PinyinCandidateKind::NbestMatch && row.text() == Some(text))
            .expect("the sentence row")
            .key()
    }

    // 074a2219 phonetic_lookup.cpp:61-105, :172-205: a normal choose at
    // column 0 replaces the tokenless head with a shorter forcing, and a clear
    // of column 0 removes it. An n-best choose whose first differing phrase
    // covers the rest of the continuation then clears a cell whose head is
    // gone, inside its constraint write.
    #[test]
    #[should_panic(expected = "the pin asserts at phonetic_lookup.cpp:88-105")]
    fn the_nbest_check_answers_a_write_over_a_continuation_without_its_head() {
        use crate::editor::PinyinCandidateKind;
        use crate::input::Column;
        let (_user, mut context, mut instance, ni) =
            nihao_after_a_tokenless_choose("nbest-continuation-check");
        let mut session = context.session(&mut instance);
        let _ = session.choose_candidate(Column::new(0), ni, PinyinCandidateKind::Normal);
        assert!(session.clear_constraint(Column::new(0)));
        let key = guessed_sentence_row(&mut session, "你号");
        assert!(key.nbest_index > 0, "a row that differs from the best one");
        assert!(session.has_nbest_rank(key.nbest_index));
        assert!(!session.can_choose_nbest(key.nbest_index));
        assert!(session.can_choose_nbest(0), "the best row writes nothing");
        let _ = session.choose_candidate(Column::new(0), key, PinyinCandidateKind::NbestMatch);
    }

    // 074a2219 phonetic_lookup.cpp:61-105: while the tokenless head stands,
    // a clear inside the continuation answers through it, so an n-best choose
    // over the continuation does not assert although the continuation exists.
    #[test]
    fn the_nbest_check_allows_a_write_while_the_tokenless_head_stands() {
        use crate::editor::PinyinCandidateKind;
        use crate::input::Column;
        let (_user, mut context, mut instance, _) =
            nihao_after_a_tokenless_choose("nbest-continuation-allowed");
        let mut session = context.session(&mut instance);
        let key = guessed_sentence_row(&mut session, "你号");
        assert!(key.nbest_index > 0, "a row that differs from the best one");
        assert!(!session.constraints_intact());
        assert!(session.can_choose_nbest(key.nbest_index));
        let _ = session.choose_candidate(Column::new(0), key, PinyinCandidateKind::NbestMatch);
    }

    // Register row 113 covers a store fault during training. Only a planted
    // user bigram reaches it, so the training check, which answers for the faults a
    // C API call can reach, does not.
    #[test]
    #[should_panic(expected = "the pin asserts at phonetic_lookup.h:903")]
    fn a_planted_store_fault_aborts_production_and_not_the_check() {
        let user = TempUserDir::new("train-probe-store-abort");
        let gram = |tokens: &[u32]| {
            let mut value = 0_u32.to_le_bytes().to_vec();
            for &token in tokens {
                value.extend_from_slice(&token.to_le_bytes());
                value.extend_from_slice(&0_u32.to_le_bytes());
            }
            value
        };
        let (lo, hi) = (2_u32, 0xFFFF_FFF0_u32);
        plant_bigram(
            &user.path,
            &[(
                crate::dictionary::vocab::SENTENCE_START
                    .to_le_bytes()
                    .to_vec(),
                gram(&[lo, hi, lo, hi, lo]),
            )],
        );
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihao"),
            Ok(5)
        );
        assert!(guess(&context, &mut instance));
        choose_a_phrase_and_reguess(&context, &mut instance);
        assert!(context.session(&mut instance).can_train(0));
        let _ = context.train(&instance, 0);
    }

    // Rust contract: probing a training fault preserves the user store.
    #[test]
    fn the_training_check_observes_nothing_and_leaves_the_store_clean() {
        let user = TempUserDir::new("train-probe-pure");
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihao"),
            Ok(5)
        );
        assert!(guess(&context, &mut instance));
        choose_a_phrase_and_reguess(&context, &mut instance);
        let modified = context.runtime.user_store().is_modified();
        assert!(context.session(&mut instance).can_train(0));
        assert_eq!(context.runtime.user_store().is_modified(), modified);
        assert!(
            context
                .user_store()
                .bigram_successors(crate::dictionary::vocab::SENTENCE_START)
                .unwrap()
                .is_empty()
        );
        assert!(context.train(&instance, 0).unwrap());
        assert!(context.runtime.user_store().is_modified());
        assert!(
            !context
                .user_store()
                .bigram_successors(crate::dictionary::vocab::SENTENCE_START)
                .unwrap()
                .is_empty()
        );
    }
}

#[cfg(feature = "tkrzw")]
mod native_full_data {
    use crate::dictionary::user::DictionaryLaw;
    use crate::editor::engine::{CandidateKind, Selection};
    use crate::editor::tests::test_fixture::{native_fixture::*, *};
    use crate::editor::{Context, Instance};
    use crate::input::OptionBits;
    const NORMAL: CandidateKind = CandidateKind::Phrase;
    const NBEST: CandidateKind = CandidateKind::Sentence;
    fn row(
        kind: CandidateKind,
        text: &str,
        rank: Option<u8>,
    ) -> (CandidateKind, String, Option<u8>) {
        (kind, text.to_owned(), rank)
    }
    fn rows<F: crate::editor::flavor::Flavor>(
        context: &Context<F>,
        instance: &mut Instance<F>,
        offset: usize,
    ) -> Vec<(CandidateKind, String, Option<u8>)> {
        native_window(context, instance, offset)
            .iter()
            .map(|item| {
                row(
                    item.kind(),
                    item.text().as_str().unwrap(),
                    crate::editor::engine::session::tests::nbest_rank(item),
                )
            })
            .collect()
    }
    // Frozen observations: deep-choose/nihao@10 and last-choose/shi.
    #[test]
    fn choosing_a_deep_or_last_row_constrains_its_span() {
        struct Case {
            input: &'static str,
            count: u32,
            index: u32,
            text: &'static str,
            cursor: i32,
            window: u32,
            head: Vec<(CandidateKind, String, Option<u8>)>,
        }
        let after_ni = |first: &str| {
            let mut head = vec![
                row(NBEST, &format!("{first}好"), Some(0)),
                row(NBEST, &format!("{first}号"), Some(1)),
                row(NBEST, &format!("{first}豪"), Some(2)),
            ];
            head.extend(["好", "号", "豪", "浩", "毫"].map(|text| row(NORMAL, text, None)));
            head
        };
        let cases = [
            Case {
                input: "nihao",
                count: 126,
                index: 10,
                text: "溺",
                cursor: 2,
                window: 96,
                head: after_ni("溺"),
            },
            Case {
                input: "shi",
                count: 280,
                index: 279,
                text: "篒",
                cursor: 3,
                window: 1,
                head: vec![row(NBEST, "篒", Some(0))],
            },
        ];
        for case in cases {
            let user = TempUserDir::new("pinned-deep-choose");
            let mut context = native_context::<crate::editor::Pinyin>(
                &contract_data::contract_data_dir(),
                &user.path,
            );
            context.set_options(OptionBits::from_bits_retain(0x18a));
            let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
            assert_eq!(
                context
                    .bind_instance(&mut instance)
                    .parse_full_more(case.input),
                Ok(case.input.len())
            );
            assert!(guess(&context, &mut instance));
            let before = rows(&context, &mut instance, 0);
            assert_eq!(before.len(), case.count as usize);
            assert_eq!(before[case.index as usize], row(NORMAL, case.text, None));
            let selected = published(&context, &mut instance, 0, case.text);
            assert_ne!(
                choose(&context, &mut instance, &selected),
                Selection::Refused
            );
            assert_eq!(i32::from(selected.end), case.cursor);
            assert!(guess(&context, &mut instance));
            let window = rows(&context, &mut instance, usize::from(selected.end));
            assert_eq!(window.len(), case.window as usize);
            assert_eq!(window[..case.head.len()], case.head);
            assert_eq!(
                sentence(&context, &instance, 0),
                Some(case.head[0].1.clone())
            );
        }
    }

    // 074a2219 pinyin.cpp:2515–2520 applies the selected tail rank against result zero.
    #[test]
    fn choosing_a_nonzero_nbest_row_trains_the_selected_result() {
        let user = TempUserDir::new("nonzero-nbest");
        let mut context = native_context::<crate::editor::Pinyin>(
            &contract_data::contract_data_dir(),
            &user.path,
        );
        context.set_options(OptionBits::from_bits_retain(0x18a));
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihao"),
            Ok(5)
        );
        assert_eq!(context.read_instance(&instance).parsed_input_length(), 5);
        assert!(guess(&context, &mut instance));
        let before = rows(&context, &mut instance, 0);
        assert_eq!(before.len(), 126);
        assert_eq!(before[1], row(NORMAL, "你", None));
        let first = published(&context, &mut instance, 0, "你");
        assert_eq!(first.end, 2);
        assert_ne!(choose(&context, &mut instance, &first), Selection::Refused);
        assert!(guess(&context, &mut instance));
        let after = rows(&context, &mut instance, 2);
        assert_eq!(after.len(), 95);
        assert_eq!(
            &after[..2],
            &[row(NBEST, "你好", Some(0)), row(NBEST, "你号", Some(2))]
        );
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .select_nbest_rank(after[1].2.unwrap()),
            Selection::Completed
        );
        assert!(guess(&context, &mut instance));
        assert_eq!(sentence(&context, &instance, 0).as_deref(), Some("你号"));
        assert!(context.train(&instance, 0).unwrap());
        assert!(
            context
                .bind_instance(&mut instance)
                .segment_phrases(&crate::dictionary::ucs4::PhraseText::from("你号"))
                .unwrap()
        );
        assert_eq!(context.read_instance(&instance).phrase_count(), 2);
        for (index, token, frequency) in [(0, 16781861, 53370), (1, 16779448, 32211)] {
            assert_eq!(
                context.read_instance(&instance).phrase_token(index),
                Some(token)
            );
            assert_eq!(unigram(&context, token), Some(frequency));
        }
    }

    // 074a2219 phonetic_lookup.cpp:120–167 revalidates a forcing against the current matrix.
    #[rstest::rstest]
    #[case::pinyin(DictionaryLaw::Pinyin, 0x18a)]
    #[case::zhuyin(DictionaryLaw::Zhuyin, 0x8)]
    fn a_forcing_over_an_abbreviation_is_revalidated_as_the_pin_does(
        #[case] law: DictionaryLaw,
        #[case] options: u32,
    ) {
        match law {
            DictionaryLaw::Pinyin => {
                a_forcing_over_an_abbreviation_is_revalidated_as_the_pin_does_under::<
                    crate::editor::Pinyin,
                >(options)
            }
            DictionaryLaw::Zhuyin => {
                a_forcing_over_an_abbreviation_is_revalidated_as_the_pin_does_under::<
                    crate::editor::Zhuyin,
                >(options)
            }
        }
    }

    fn a_forcing_over_an_abbreviation_is_revalidated_as_the_pin_does_under<
        F: crate::editor::flavor::Flavor,
    >(
        options: u32,
    ) {
        let law = F::DICTIONARY_LAW;
        let zhuyin = law == DictionaryLaw::Zhuyin;
        let user = TempUserDir::new("constraint-revalidation");
        let mut context = native_context::<F>(&contract_data::contract_data_dir(), &user.path);
        context.set_options(OptionBits::from_bits_retain(options));
        let mut instance = native_instance(&context);
        let parse = |instance: &mut Instance<F>, text: &str| {
            let mut view = context.bind_instance(instance);
            let consumed = if zhuyin {
                view.parse_full_more_zhuyin(text)
            } else {
                view.parse_full_more(text)
            };
            assert_eq!(consumed, Ok(text.len()));
            assert_eq!(
                context.read_instance(instance).parsed_input_length(),
                text.len()
            );
        };
        let decoded = |instance: &mut Instance<F>, text: &str| {
            parse(instance, text);
            assert!(guess(&context, instance));
            sentence(&context, instance, 0)
        };
        parse(&mut instance, "zhg");
        assert_eq!(
            (0..=3)
                .map(|offset| {
                    context
                        .read_instance(&instance)
                        .abi_key_at(
                            offset,
                            if zhuyin {
                                crate::editor::engine::Law::Zhuyin
                            } else {
                                crate::editor::engine::Law::Pinyin
                            },
                        )
                        .map(|item| (item.packed, item.begin, item.end))
                })
                .collect::<Vec<_>>(),
            [Some((23, 0, 2)), None, Some((7, 2, 3)), None]
        );
        assert!(guess(&context, &mut instance));
        assert_eq!(sentence(&context, &instance, 0).as_deref(), Some("中国"));
        let before = rows(&context, &mut instance, 0);
        assert_eq!(before.len(), 2025);
        let second = if zhuyin {
            row(NORMAL, "这个", None)
        } else {
            row(NBEST, "这个", Some(2))
        };
        assert_eq!(
            before[..3],
            [
                row(NBEST, "中国", Some(0)),
                second,
                row(NORMAL, "整个", None)
            ]
        );
        let selected = published(&context, &mut instance, 0, "整个");
        assert_ne!(
            choose(&context, &mut instance, &selected),
            Selection::Refused
        );
        assert_eq!(selected.end, 3);

        assert!(guess(&context, &mut instance));
        assert_eq!(sentence(&context, &instance, 0).as_deref(), Some("整个"));
        let after = rows(&context, &mut instance, 0);
        assert_eq!(after.len(), 2025);
        assert_eq!(
            after[..3],
            [
                row(NBEST, "整个", Some(0)),
                row(NORMAL, "中国", None),
                row(NORMAL, "这个", None)
            ]
        );

        parse(&mut instance, "zh");
        assert_eq!(decoded(&mut instance, "zhg").as_deref(), Some("整个"));

        assert_eq!(decoded(&mut instance, "zh").as_deref(), Some("中"));
        assert_eq!(decoded(&mut instance, "zhg").as_deref(), Some("中国"));
    }
}
