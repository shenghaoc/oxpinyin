use super::{phrase_segment, phrase_segment_ucs4};
use crate::dictionary::vocab::PhraseEntry;

use crate::{
    conversion::model::{LanguageModel, PhraseList},
    dictionary::vocab::{PhraseToken, SyllableKey},
};

/// A tiny dictionary: the text → tokens reverse map the span DP probes.
struct Dict {
    entries: Vec<(String, PhraseToken)>,
}

impl Dict {
    fn parse(rows: &[(&str, u32)]) -> Self {
        Self {
            entries: rows
                .iter()
                .map(|(text, token)| ((*text).to_owned(), *token))
                .collect(),
        }
    }
}

impl PhraseList for Dict {
    type Syllable = SyllableKey;
    type Error = core::convert::Infallible;

    fn lookup(&self, _syllables: &[Self::Syllable]) -> Result<Vec<PhraseEntry>, Self::Error> {
        Ok(Vec::new())
    }

    fn tokens_for_text(&self, text: &str) -> Vec<PhraseToken> {
        self.entries
            .iter()
            .filter(|(stored, _)| stored == text)
            .map(|(_, token)| *token)
            .collect()
    }
}

/// A dictionary whose raw UCS-4 rows are the only lookup source.
struct RawDict {
    entries: Vec<(Vec<u32>, PhraseToken)>,
}

impl PhraseList for RawDict {
    type Syllable = SyllableKey;
    type Error = core::convert::Infallible;

    fn lookup(&self, _syllables: &[Self::Syllable]) -> Result<Vec<PhraseEntry>, Self::Error> {
        Ok(Vec::new())
    }

    fn tokens_for_ucs4(&self, ucs4: &[u32]) -> Vec<PhraseToken> {
        self.entries
            .iter()
            .filter(|(stored, _)| stored == ucs4)
            .map(|(_, token)| *token)
            .collect()
    }
}

/// A model whose row read reports the checked-read failure the pin
/// asserts on.
struct CheckedModel;

impl LanguageModel for CheckedModel {
    fn amplification_lambda(&self) -> f32 {
        0.312_699
    }

    type Error = &'static str;

    fn nbest_successors_in_row<'a>(
        &self,
        _prev: &PhraseToken,
        _row: &'a mut crate::conversion::model::NbestStepRow,
    ) -> Result<Option<crate::conversion::model::NbestSuccessors<'a>>, Self::Error> {
        Err("read after check")
    }

    fn is_read_after_check(&self, _error: &Self::Error) -> bool {
        true
    }
}

// Basis: Rust raw UCS-4 lookup contract and phrase_lookup.cpp:119–157 at 074a2219.
#[test]
fn a_raw_surrogate_key_segments_to_its_token() {
    let dictionary = RawDict {
        entries: vec![(vec![0xd800], 3)],
    };
    let gram = [1_u32, 3, 1]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let model = Rows {
        row: crate::conversion::model::MergedGram::merge(None, Some(gram)).expect("whole row"),
    };
    let (matched, result) =
        phrase_segment_ucs4(&dictionary, &model, &[0xd800]).expect("infallible model");
    assert!(matched);
    assert_eq!(result[0], 3);
}

// Basis: Rust raw UCS-4 lookup contract and phrase_lookup.cpp:119–157 at 074a2219.
#[test]
fn a_scalar_prefix_row_is_read_before_the_non_scalar() {
    use crate::conversion::model::{NbestStepRow, NbestSuccessors, NbestTokenCosts};
    use crate::dictionary::vocab::SENTENCE_START;

    struct Recording(std::cell::RefCell<Vec<u32>>);
    impl LanguageModel for Recording {
        fn amplification_lambda(&self) -> f32 {
            0.312_699
        }

        type Error = core::convert::Infallible;

        fn nbest_successors_in_row<'a>(
            &self,
            prev: &PhraseToken,
            _: &'a mut NbestStepRow,
        ) -> Result<Option<NbestSuccessors<'a>>, Self::Error> {
            self.0.borrow_mut().push(*prev);
            Ok(Some(NbestSuccessors::Miss))
        }

        fn nbest_token_costs(&self, _: &PhraseToken) -> Result<NbestTokenCosts, Self::Error> {
            Ok(NbestTokenCosts {
                elem: Some(2.0_f64.powf(-0.001)),
                lambda: 0.0,
                unigram_lambda: 1.0,
            })
        }
    }

    let dictionary = RawDict {
        entries: vec![(vec![0x4f60], 3)],
    };
    let model = Recording(std::cell::RefCell::default());
    let (matched, result) = phrase_segment_ucs4(&dictionary, &model, &[0x4f60, 0xd800]).unwrap();
    assert!(!matched);
    assert_eq!(result, [0, 0]);
    assert!(model.0.borrow().contains(&SENTENCE_START));
}

// Basis: ngram_kyotodb.cpp:131–139 at 074a2219.
#[test]
fn a_checked_read_failure_is_the_predecessors_read_after_check_fault() {
    use crate::conversion::error::EngineError;
    let dictionary = Dict::parse(&[("你", 3)]);
    assert_eq!(
        phrase_segment(&dictionary, &CheckedModel, "你").unwrap_err(),
        EngineError::ReadAfterCheck
    );
}

// Basis: phrase_lookup.cpp:119–157,255–305 at 074a2219.
#[test]
fn prefix_faults_follow_spans_before_predecessors() {
    use crate::conversion::model::{NbestStepRow, NbestSuccessors, NbestTokenCosts};
    use std::cell::{Cell, RefCell};

    /// Each step reads its predecessor's row, then its token's costs, so
    /// the row read names the predecessor of the costs that follow.
    struct Ordered {
        prev: Cell<u32>,
        steps: RefCell<Vec<(u32, u32)>>,
    }
    impl LanguageModel for Ordered {
        fn amplification_lambda(&self) -> f32 {
            0.312_699
        }

        type Error = &'static str;

        fn nbest_successors_in_row<'a>(
            &self,
            prev: &PhraseToken,
            _: &'a mut NbestStepRow,
        ) -> Result<Option<NbestSuccessors<'a>>, Self::Error> {
            self.prev.set(*prev);
            Ok(None)
        }

        fn nbest_token_costs(&self, token: &PhraseToken) -> Result<NbestTokenCosts, Self::Error> {
            let pair = (self.prev.get(), *token);
            self.steps.borrow_mut().push(pair);
            match pair {
                (4, 5) => Err("first span's second predecessor"),
                (3, 6) => Err("later span's first predecessor"),
                _ => Ok(NbestTokenCosts {
                    elem: Some(0.5),
                    lambda: 0.0,
                    unigram_lambda: 1.0,
                }),
            }
        }
    }
    let dictionary = Dict::parse(&[("a", 3), ("a", 4), ("b", 5), ("bc", 6)]);
    let model = Ordered {
        prev: Cell::new(0),
        steps: RefCell::default(),
    };
    let error = phrase_segment(&dictionary, &model, "abc").unwrap_err();
    assert_eq!(error, crate::editor::engine::EngineError::Failure);
    assert_eq!(*model.steps.borrow(), [(1, 3), (1, 4), (3, 5), (4, 5)]);
}

// Basis: phrase_lookup.cpp:119–157,255–305 at 074a2219.
#[test]
fn a_missing_row_is_read_once_per_span_and_the_unigram_branch_goes_on() {
    use crate::conversion::model::{NbestStepRow, NbestSuccessors};

    struct Missing(std::cell::RefCell<Vec<u32>>);
    impl LanguageModel for Missing {
        fn amplification_lambda(&self) -> f32 {
            0.312_699
        }

        type Error = core::convert::Infallible;

        fn nbest_successors_in_row<'a>(
            &self,
            prev: &PhraseToken,
            row: &'a mut NbestStepRow,
        ) -> Result<Option<NbestSuccessors<'a>>, Self::Error> {
            row.get_or_try_init::<Self::Error>(|| {
                self.0.borrow_mut().push(*prev);
                Ok(None)
            })?;
            Ok(Some(NbestSuccessors::Miss))
        }

        fn nbest_token_costs(
            &self,
            _: &PhraseToken,
        ) -> Result<crate::conversion::model::NbestTokenCosts, Self::Error> {
            Ok(crate::conversion::model::NbestTokenCosts {
                elem: Some(0.25),
                lambda: 0.0,
                unigram_lambda: 1.0,
            })
        }
    }

    let dictionary = Dict::parse(&[("a", 3), ("a", 5), ("b", 4)]);
    let model = Missing(std::cell::RefCell::default());
    let (matched, result) = phrase_segment(&dictionary, &model, "ab").unwrap();
    assert!(matched);
    assert_eq!(result, [3, 4]);
    assert_eq!(*model.0.borrow(), [1, 3, 5]);
}

/// A model whose every predecessor's merged row is `row`, pricing the
/// bigram branch only for an item read from it.
struct Rows {
    row: crate::conversion::model::MergedGram,
}

impl LanguageModel for Rows {
    fn amplification_lambda(&self) -> f32 {
        0.312_699
    }

    type Error = core::convert::Infallible;

    fn nbest_successors_in_row<'a>(
        &self,
        _: &PhraseToken,
        row: &'a mut crate::conversion::model::NbestStepRow,
    ) -> Result<Option<crate::conversion::model::NbestSuccessors<'a>>, Self::Error> {
        Ok(Some(
            row.get_or_try_init::<Self::Error>(|| Ok(Some(self.row.clone())))?
                .map_or(
                    crate::conversion::model::NbestSuccessors::Miss,
                    crate::conversion::model::NbestSuccessors::Row,
                ),
        ))
    }

    /// The bigram branch is the item's `freq / total` in f32; the unigram
    /// branch never steps.
    fn nbest_token_costs(
        &self,
        _: &PhraseToken,
    ) -> Result<crate::conversion::model::NbestTokenCosts, Self::Error> {
        Ok(crate::conversion::model::NbestTokenCosts {
            elem: Some(0.0),
            lambda: 1.0,
            unigram_lambda: 1.0,
        })
    }
}

// Basis: phrase_lookup.cpp:255–305 and ngram.cpp:231–248,303–349 at 074a2219.
#[test]
fn a_predecessor_row_the_pin_cannot_read_refuses_the_segment() {
    use crate::conversion::error::EngineError;
    use crate::conversion::model::MergedGram;
    let dictionary = Dict::parse(&[("你", 3)]);
    let short_merge = Rows {
        row: MergedGram::merge(Some(segment_system_gram()), Some(vec![0, 0])).unwrap(),
    };
    for (sentence, found, expected) in [("", true, &[][..]), ("无", false, &[0])] {
        let (matched, result) = phrase_segment(&dictionary, &short_merge, sentence).unwrap();
        assert_eq!(matched, found);
        assert_eq!(result, expected);
    }
    let short_alone = Rows {
        row: MergedGram::merge(None, Some(vec![0, 0])).unwrap(),
    };
    assert_eq!(
        phrase_segment(&dictionary, &short_alone, "你").unwrap_err(),
        EngineError::UnsafeLookupPredecessor
    );
    let whole = Rows {
        row: MergedGram::merge(Some(segment_system_gram()), None).unwrap(),
    };
    let (matched, result) = phrase_segment(&dictionary, &whole, "你").unwrap();
    assert!(matched);
    assert_eq!(result[0], 3);
}

/// A one-item system gram (total 1, token 3 with count 1) for the
/// segment's sentence-start predecessor row.
fn segment_system_gram() -> Vec<u8> {
    let mut value = 1_u32.to_le_bytes().to_vec();
    value.extend_from_slice(&3_u32.to_le_bytes());
    value.extend_from_slice(&1_u32.to_le_bytes());
    value
}

// Basis: phrase_lookup.cpp:255–305 and ngram.cpp:231–248,303–349 at 074a2219.
#[test]
fn a_short_merge_aborts_the_segment() {
    crate::dictionary::store::death_test::assert_aborts(
        "conversion::phrase::tests::a_short_merge_aborts_the_segment",
        || {
            let dictionary = Dict::parse(&[("你", 3)]);
            let short_merge = Rows {
                row: crate::conversion::model::MergedGram::merge(
                    Some(segment_system_gram()),
                    Some(vec![0, 0]),
                )
                .unwrap(),
            };
            let _ = phrase_segment(&dictionary, &short_merge, "你");
        },
    );
}
// Basis: phrase_lookup.cpp:348–405 at 074a2219.
#[test]
fn ieee_relax_and_best_keep_first_on_ties_and_nan() {
    use super::{Node, Step};
    let node = |token, poss| Node {
        token,
        prev: 1,
        last_step: Some(0),
        poss,
    };
    let mut step = Step::default();
    step.relax(node(3, f32::NAN));
    step.relax(node(3, 10.0));
    step.relax(node(4, f32::INFINITY));
    assert!(step.best().unwrap().poss.is_nan());
    let mut step = Step::default();
    step.relax(node(3, f32::NEG_INFINITY));
    step.relax(node(4, f32::NEG_INFINITY));
    assert_eq!(step.best().unwrap().token, 3);
    step.relax(node(3, f32::NAN));
    assert_eq!(step.best().unwrap().poss, f32::NEG_INFINITY);
    step.relax(node(4, 1.0));
    assert_eq!(step.best().unwrap().token, 4);
}
