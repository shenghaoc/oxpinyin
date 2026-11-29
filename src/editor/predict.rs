//! Phrase prediction: the prefix → token resolution seeding
//! `guess_sentence_with_prefix`, and the merged suggestion rows
//! `_compute_predicted_prefix_candidates` ranks.

use rustc_hash::{FxHashMap, FxHashSet};

use crate::dictionary::model::Dictionary;
use crate::dictionary::user::UserStore;
use crate::dictionary::vocab::{PhraseText, PhraseToken};
use crate::editor::instance::{InstanceState, InstanceView};
use crate::editor::runtime::RuntimeDict;
use crate::marshal::phrase_text_bytes;

/// Minimum user-bigram count for a predicted successor.
///
/// Copied from `_compute_predicted_bigram_candidates`:
/// `const guint32 filter = 10` (`pinyin.cpp:2311`) and
/// `if (phrase_item->m_count < filter) continue` (`pinyin.cpp:2349-2350`).
/// Not a design choice — public `pinyin_train` first-seeds 69, so the
/// 9-vs-10 edge is planted in the union data, not trained.
const BIGRAM_FILTER: u32 = 10;

/// Where a predicted row comes from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PredictedSource {
    /// A user-bigram successor of a prefix token (`PREDICTED_BIGRAM_CANDIDATE`).
    Bigram,
    /// A phrase-table suggestion that starts with the prefix
    /// (`PREDICTED_PREFIX_CANDIDATE`).
    Prefix,
}

/// One predicted row, in its final order.
#[derive(Clone, Copy, Debug)]
pub struct PredictedRow<'a> {
    /// The text the row displays.
    pub text: &'a PhraseText,
    /// The row's phrase token.
    pub token: u32,
    /// Where the row comes from.
    pub source: PredictedSource,
}

/// Why a prediction refuses.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PredictionFault {
    /// A user bigram value has a partial item tail after a whole item. The pin reads
    /// past it (`retrieve_all`, `ngram.cpp:143`).
    PartialBigramTail,
}

#[cfg(any(test, feature = "unstable-abi"))]
impl PredictionFault {
    /// The warning line the libpinyin C facade logs for this refusal.
    #[must_use]
    pub const fn warning(self) -> &'static str {
        match self {
            Self::PartialBigramTail => {
                "pinyin_guess_predicted_candidates: a user bigram value has a partial item tail \
                 (upstream reads past it, ngram.cpp:143)"
            }
        }
    }
}

/// One predicted item before sort/dedup.
struct Predicted {
    text: PhraseText,
    phrase_length: usize,
    token: u32,
    source: PredictedSource,
    frequency: u32,
}

// _compute_prefixes, pinyin.cpp:1389–1422. reduce_tokens checks each suffix separately,
// phrase_large_table3.h:95.
/// Resolves suffixes of the prefix's outward UCS-4 words to enabled phrase tokens.
/// Suffixes are visited shortest first up to [`crate::dictionary::vocab::MAX_PHRASE_LENGTH`]. A failed
/// system read contributes no system tokens for that suffix. The user table is still
/// consulted.
///
/// # Errors
///
/// Returns [`crate::editor::engine::EngineError::PinAssert`] when more than four enabled
/// tokens match a single suffix.
pub(crate) fn compute_prefixes(
    dict: &RuntimeDict,
    prefix: Option<&PhraseText>,
) -> Result<Vec<u32>, crate::editor::engine::EngineError> {
    let Some(prefix) = prefix else {
        return Ok(Vec::new());
    };
    let prefix: Vec<u32> = prefix.outward_words().collect();
    let max = prefix
        .len()
        .min(crate::dictionary::vocab::MAX_PHRASE_LENGTH);
    let mut tokens = Vec::new();
    for length in 1..=max {
        // The system and user tables' enabled tokens, sorted by library.
        let matches = dict.tokens_for_ucs4(&prefix[prefix.len() - length..]);
        // 074a2219 pinyin.cpp:1414-1420 reduces each suffix separately.
        if matches.len() > 4 {
            return Err(crate::editor::engine::EngineError::PinAssert);
        }
        tokens.extend(matches);
    }
    Ok(tokens)
}

/// The system and user phrase-table suggestion tokens for `prefix`,
/// merged in the order `_compute_predicted_prefix_candidates` receives
/// them, keeping only suggestions with a readable phrase item.
///
/// The loaded-library mask applies to both tables. The tokens are grouped by
/// library nibble ascending, and within a group they keep the UCS-4 walk order
/// and the stored token order within one text.
#[must_use]
pub(crate) fn merged_suggestions(
    dict: &RuntimeDict,
    user: &UserStore,
    prefix: &PhraseText,
) -> Vec<(u32, PhraseText)> {
    let prefix: Vec<u32> = prefix.outward_words().collect();
    let system: Vec<u32> = dict
        .system()
        .suggestion_tokens(&prefix)
        .unwrap_or_default()
        .into_iter()
        .filter(|token| dict.phrase_table_token_enabled(*token))
        .collect();
    let mut user_rows = user.lookup().suggest_after(&prefix);
    // PhraseTableEntry::search skips disabled library arrays
    // (074a2219 phrase_large_table3.cpp:40-42) in both tables.
    for (_, tokens) in &mut user_rows {
        tokens.retain(|token| dict.phrase_table_token_enabled(*token));
    }
    // Search visits raw keys; the candidate's text comes from its live item
    // (074a2219 pinyin.cpp:2391-2395, 2018-2022), including keys containing
    // UCS-4 values that cannot be represented by a Rust String.
    crate::editor::runtime::merge_suggestion_rows(&system, &user_rows)
        .into_iter()
        .filter_map(|token| dict.token_text(token).map(|text| (token, text)))
        .collect()
}

/// `_compute_predicted_bigram_candidates`'s gram walk (`pinyin.cpp:2321-2341`
/// at the pin `074a2219`): for the prefixes from last to first, `load` the
/// prefix's user gram and `merge_single_gram(merged, NULL, user)` — a copy
/// of it, or, when the prefix has no gram, the previous copy kept — and
/// stop at the first whose `get_length` is not zero; then `retrieve_all`.
/// Answers the items in stored order, duplicates included, or the one
/// warning a call refuses with where the pin reads past a partial item
/// tail after a whole item (`retrieve_all`, `ngram.cpp:143`). Where the pin asserts, the process aborts at the same
/// point of the walk: a value too short for its total (`get_length` reads
/// it, `memory_chunk.h:390`) and a gram with no whole item
/// and a total left over (`ngram.cpp:70` via `pinyin.cpp:2332`).
/// Only the prefixes the walk loads are read; a fault under any other token
/// is never reached.
///
/// # Errors
///
/// Returns [`PredictionFault::PartialBigramTail`] when a gram has a partial item tail.
///
/// # Aborts
///
/// Aborts on a gram too short for its total, and on a gram with no whole item and a
/// non-zero total.
pub(crate) fn predicted_bigram_items(
    user: &UserStore,
    prefixes: &[PhraseToken],
) -> Result<Vec<(u32, u32)>, PredictionFault> {
    let mut merged = crate::dictionary::single_gram::new_gram();
    for prev in prefixes.iter().rev() {
        if let Ok(Some(row)) = user.bigram_row(*prev) {
            // The one-sided merge copies every byte without inspecting the row
            // (`merge_single_gram`; 074a2219 ngram.cpp:286-290).
            merged = row;
        }
        if crate::dictionary::single_gram::get_length(&merged) != 0 {
            break;
        }
        match crate::dictionary::single_gram::get_total_freq(&merged) {
            Some(0) => {}
            None | Some(_) => std::process::abort(),
        }
    }
    if crate::dictionary::single_gram::get_length(&merged) == 0 {
        return Ok(Vec::new());
    }
    if !(merged.len() - crate::dictionary::single_gram::TOTAL_LEN)
        .is_multiple_of(crate::dictionary::single_gram::ITEM_LEN)
    {
        return Err(PredictionFault::PartialBigramTail);
    }
    Ok(crate::dictionary::single_gram::retrieve_all(&merged).collect())
}

/// Appends readable one- and two-character successors in gram order.
fn append_predicted_bigrams(
    dict: &RuntimeDict,
    successors: &[(u32, u32)],
    into: &mut Vec<Predicted>,
) {
    for &(token, count) in successors {
        if count < BIGRAM_FILTER || !dict.phrase_table_token_enabled(token) {
            continue;
        }
        let Some(text) = dict.token_text(token) else {
            continue;
        };
        let phrase_length = text.phrase_length();
        if !(1..=2).contains(&phrase_length) {
            continue;
        }
        into.push(Predicted {
            phrase_length,
            frequency: 0,
            text,
            token,
            source: PredictedSource::Bigram,
        });
    }
}

fn append_predicted_prefix(
    dict: &RuntimeDict,
    user: &UserStore,
    prefix: &PhraseText,
    into: &mut Vec<Predicted>,
) {
    // `m_prefix_len`, the converted word count (`pinyin.cpp:2395`, `:2401`).
    let prefix_len = prefix.outward_words().count();
    if prefix_len == 0 {
        return;
    }
    let limit = prefix_len.saturating_mul(2).saturating_add(1);
    // The merge reproduces reduce_tokens: library groups first,
    // then each DBM's UCS-4 byte cursor order. The stable length/score sort
    // preserves this collection order on ties, including user/system ties.
    for (token, text) in merged_suggestions(dict, user, prefix) {
        let phrase_length = text.phrase_length();
        if phrase_length > limit {
            continue;
        }
        // The prefix subtraction the pin applies twice (`pinyin.cpp:1976-1980`):
        // the display string is sliced from `m_begin` (`:2018-2023`) and the
        // phrase-length sort key subtracts it. Storing the sliced text here
        // drives both — the sort counts `text.chars()`, the dedup and the
        // emitted candidate reuse the same string, matching upstream's
        // `_remove_duplicated_items_by_phrase_string` on the final string.
        let display = text.skip_chars(prefix_len);
        let display_length = display
            .char_count()
            .unwrap_or_else(|| phrase_length.saturating_sub(prefix_len));
        into.push(Predicted {
            frequency: 0,
            text: display,
            phrase_length: display_length,
            token,
            source: PredictedSource::Prefix,
        });
    }
}

/// Scores after both lookups. Only bigram rows reach the ranking assertion
/// (`pinyin.cpp:1812–1825, 1855–1859, 2432–2438`). The caller passes
/// `null_token` as the predecessor, leaving the bigram term at zero.
fn score_predictions(
    items: &mut [Predicted],
    dict: &RuntimeDict,
    user: &UserStore,
    total: u64,
    lambda: f32,
) {
    for item in items {
        let unigram = dict
            .live_items()
            .effective_unigram(item.token)
            .unwrap_or_else(|| user.unigram_delta(item.token));
        if total == 0 && item.source == PredictedSource::Bigram {
            std::process::abort();
        }
        item.frequency = crate::editor::engine::amplified_frequency(unigram, total, lambda);
    }
}

/// Stably rank predicted rows by phrase length and guarded wrapping frequency
/// (`pinyin.cpp:2440-2445`). Prediction has no pinyin-span key.
fn sort_predicted(items: &mut [Predicted]) {
    crate::editor::engine::rank_by_frequency(items, |row| (row.phrase_length, 0, row.frequency));
}

impl<
    S: std::borrow::Borrow<InstanceState>,
    E: std::borrow::Borrow<crate::editor::engine::SessionState>,
> InstanceView<'_, S, E>
{
    /// The punctuations of each prediction prefix token as C string bytes, in prefix
    /// order then table order, keeping the first of equal strings
    /// (`pinyin.cpp:2468-2494` at 074a2219). The pin's `g_strv_contains` compares C
    /// strings with `g_str_equal`; `phrase_text_bytes` is that string, so equal bytes
    /// are the test.
    #[must_use]
    pub(crate) fn prefix_punctuations(&self) -> Vec<Vec<u8>> {
        let mut puncts: Vec<Vec<u8>> = Vec::new();
        let mut seen: FxHashSet<Vec<u8>> = FxHashSet::default();
        for token in self.session.candidate_prefixes() {
            for punct in self.dict.punctuations(*token) {
                let bytes = phrase_text_bytes(&punct).into_owned();
                if seen.insert(bytes.clone()) {
                    puncts.push(bytes);
                }
            }
        }
        puncts
    }
}

impl<
    S: std::borrow::BorrowMut<InstanceState>,
    E: std::borrow::BorrowMut<crate::editor::engine::SessionState>,
> InstanceView<'_, S, E>
{
    /// Empties the prediction prefixes (`m_prefixes`).
    pub(crate) fn clear_candidate_prefixes(&mut self) {
        self.session.set_candidate_prefixes(core::iter::empty());
    }

    /// Runs `pinyin_guess_predicted_candidates` (`pinyin.cpp:2411-2451`) after the
    /// caller freed its previous rows: stores the prefix tokens, then calls `publish`
    /// for each predicted row in its final order. `lambda` is the `table.conf` value.
    /// Returns false, with no row published, for a missing prefix or a prefix that
    /// resolves to no token.
    ///
    /// # Errors
    ///
    /// Returns [`PredictionFault`] when the gram walk refuses. No row is published.
    ///
    /// # Aborts
    ///
    /// Aborts where the pin asserts: more than four tokens for one prefix suffix, the
    /// gram faults of the walk, and a bigram row ranked under a zero unigram total.
    pub(crate) fn guess_predicted(
        &mut self,
        prefix: Option<&PhraseText>,
        lambda: f32,
        mut publish: impl FnMut(PredictedRow<'_>),
    ) -> Result<bool, PredictionFault> {
        // `_compute_prefixes`' validating `reduce_tokens` (`pinyin.cpp:2424`,
        // `:1415`; `phrase_large_table3.h:95`) asserts on a tail substring with
        // more than four tokens, before the empty check.
        let Ok(prefixes) = compute_prefixes(&self.dict, prefix) else {
            std::process::abort();
        };
        // `m_prefixes` is emptied and refilled before the empty check
        // (`pinyin.cpp:2423-2426`).
        self.session.set_candidate_prefixes(prefixes);
        let prefixes = self.session.candidate_prefixes();
        let Some(prefix) = prefix.filter(|_| !prefixes.is_empty()) else {
            return Ok(false);
        };

        // `_compute_predicted_bigram_candidates` (`pinyin.cpp:2310-2341`). A
        // gram the pin reads past in its walk is refused here: one warning and
        // `false`, with the candidate list left empty in both APIs (the short
        // and the residual-total grams abort inside the walk).
        let successors = predicted_bigram_items(self.user, prefixes)?;

        let mut items = Vec::new();
        append_predicted_bigrams(&self.dict, &successors, &mut items);
        append_predicted_prefix(&self.dict, self.user, prefix, &mut items);
        score_predictions(
            &mut items,
            &self.dict,
            self.user,
            self.lm.amplified_total(),
            lambda,
        );
        sort_predicted(&mut items);

        // Dedup retains the numerically higher score even if the pin's signed
        // comparator put it later (`pinyin.cpp:2128-2136`). Equal scores keep
        // the first row. The winner remains at its original sorted position.
        let mut winners = FxHashMap::default();
        for (index, item) in items.iter().enumerate() {
            let winner = winners.entry(&item.text).or_insert(index);
            if item.frequency > items[*winner].frequency {
                *winner = index;
            }
        }
        for (index, item) in items.iter().enumerate() {
            if winners.get(&item.text) != Some(&index) {
                continue;
            }
            publish(PredictedRow {
                text: &item.text,
                token: item.token,
                source: item.source,
            });
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
