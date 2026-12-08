use super::*;
use crate::dictionary::user::toned_key;
use crate::editor::{Context, Pinyin};
use crate::input::syllable_key::SyllableKey;

// 074a2219 pinyin.cpp:1413–1415,2389–2395 searches live prefix and suggestion tables.
#[test]
fn prediction_reads_imports_after_its_first_query() {
    let user = tempfile::tempdir().unwrap();
    let system = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/w3")
        .join(crate::__internal::DEFAULT_STORE_EXT);
    let mut ctx = Context::<Pinyin>::open(
        &system,
        Some(user.path()),
        &mut crate::editor::tests::test_fixture::print_event,
    )
    .unwrap();
    let prefix = PhraseText::from("龘");
    let dict = ctx.runtime.dict();
    assert!(merged_suggestions(&dict, ctx.runtime.user_store(), &prefix).is_empty());
    let key = toned_key(SyllableKey::from_text("da").unwrap().index(), 2).unwrap();
    let token = ctx
        .user_store_mut()
        .add_phrase(&PhraseText::from("龘龘"), &[key, key], Some(7))
        .unwrap();
    let rows = merged_suggestions(&ctx.runtime.dict(), ctx.runtime.user_store(), &prefix);
    assert!(rows.iter().any(|row| row.token == token), "{rows:?}");
}

mod native {

    use crate::editor::tests::test_fixture::{native_fixture::*, *};
    use crate::editor::{Context, Instance};
    use crate::input::OptionBits;

    fn prefix_guess<F: crate::editor::flavor::Flavor>(
        context: &Context<F>,
        instance: &mut Instance<F>,
        prefix: &str,
    ) -> bool {
        let prefixes =
            crate::editor::predict::compute_prefixes(&context.runtime.dict(), Some(&prefix.into()));
        let mut view = context.bind_instance(instance);
        let has_keys = view.mode_has_keys();
        view.guess_sentence_with_prefix_and_matrix(&prefixes, has_keys)
            .unwrap()
    }

    // Rust contract: a prefix seeds a sentence guess on an active matrix.
    #[test]
    fn prefix_seeded_sentence_guess() {
        let (context, mut instance) = pinyin_instance();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihao"),
            Ok(5)
        );
        assert!(prefix_guess(&context, &mut instance, "你好"));
        assert!(sentence(&context, &instance, 0).unwrap().contains("你好"));
        let (context, mut fresh) = pinyin_instance();
        assert!(!prefix_guess(&context, &mut fresh, "你好"));
    }

    // 074a2219 zhuyin.cpp:1146–1175,1473–1489 ranks with the longest retained prefix.
    #[test]
    fn dynamic_ranking_uses_the_longest_retained_prefix() {
        let user = TempUserDir::new("prefix-ranking");
        let mut context = native_context::<crate::editor::Zhuyin>(&system_dir(), &user.path);
        let mut instance = native_instance(&context);
        let [short, long, hao, number] =
            ["好", "你好", "好", "号"].map(|text| tokens(&context, text)[0]);
        for (previous, next) in [
            (crate::dictionary::vocab::SENTENCE_START, hao),
            (short, hao),
            (long, number),
        ] {
            crate::dictionary::user::seed_bigram(
                context.runtime.user_store_mut(),
                previous,
                &[(next, 1_000_000)],
            );
        }
        context.set_options(OptionBits::DYNAMIC_ADJUST);
        assert!(!prefix_guess(&context, &mut instance, "你好"));
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more_zhuyin("hao"),
            Ok(3)
        );
        let rank = |context: &Context<crate::editor::Zhuyin>,
                    instance: &mut Instance<crate::editor::Zhuyin>| {
            let window = native_window(context, instance, 0);
            let position = |text| {
                window
                    .iter()
                    .position(|row| row.text().as_str() == Some(text))
                    .unwrap()
            };
            position("号") < position("好")
        };
        assert!(rank(&context, &mut instance));
        context.set_options(OptionBits::empty());
        assert!(!rank(&context, &mut instance));
        context.set_options(OptionBits::DYNAMIC_ADJUST);
        assert!(rank(&context, &mut instance));
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more_zhuyin(""),
            Ok(0)
        );
        assert!(!guess(&context, &mut instance));
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more_zhuyin("hao"),
            Ok(3)
        );
        assert!(!rank(&context, &mut instance));
        assert!(prefix_guess(&context, &mut instance, "你好"));
        context.bind_instance(&mut instance).full_reset();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more_zhuyin("hao"),
            Ok(3)
        );
        assert!(!rank(&context, &mut instance));
    }
}

#[test]
fn predicted_sort_is_stable_and_uses_wrapping_frequency_after_length() {
    use super::{Predicted, PredictedSource, sort_predicted};
    let mut items: Vec<_> = [(1, 2, 1), (2, 3, 0), (3, 2, u32::MAX), (4, 2, 1), (5, 2, 0)]
        .into_iter()
        .map(|(token, phrase_length, frequency)| Predicted {
            text: PhraseText::from("test"),
            phrase_length,
            token,
            source: PredictedSource::Prefix,
            frequency,
        })
        .collect();
    sort_predicted(&mut items);
    assert_eq!(
        items.iter().map(|i| i.token).collect::<Vec<_>>(),
        [2, 1, 4, 5, 3]
    );
}
