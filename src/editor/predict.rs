//! Phrase prediction: the prefix → token resolution seeding
//! `guess_sentence_with_prefix`, and the merged suggestion rows
//! `_compute_predicted_prefix_candidates` ranks.

use rustc_hash::FxHashMap;

use crate::dictionary::model::{Dictionary, UnreadableRows};
use crate::dictionary::ucs4::PhraseText;
use crate::dictionary::user::UserStore;
use crate::dictionary::vocab::PhraseToken;
use crate::editor::instance::{InstanceState, InstanceView};
use crate::editor::runtime::RuntimeDict;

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
pub(crate) enum PredictedSource {
    /// A user-bigram successor of a prefix token (`PREDICTED_BIGRAM_CANDIDATE`).
    Bigram,
    /// A phrase-table suggestion that starts with the prefix
    /// (`PREDICTED_PREFIX_CANDIDATE`).
    Prefix,
}

/// One predicted row, in its final order.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PredictedRow<'a> {
    /// The text the row displays, or `None` for the sole row whose phrase item cannot be
    /// read.
    pub text: Option<&'a PhraseText>,
    /// The row's phrase token.
    pub token: u32,
    /// Where the row comes from.
    pub source: PredictedSource,
}

/// Why a prediction refuses.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum PredictError {
    /// A user bigram value has a partial item tail after a whole item. The pin reads
    /// past it (`retrieve_all`, `ngram.cpp:143`).
    #[error("a user bigram value has a partial item tail")]
    PartialBigram,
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
/// # Panics
///
/// Panics when more than four enabled tokens match a single suffix: the pin's
/// `reduce_tokens` asserts (`phrase_large_table3.h:95`).
pub(crate) fn compute_prefixes(dict: &RuntimeDict, prefix: Option<&PhraseText>) -> Vec<u32> {
    let Some(prefix) = prefix else {
        return Vec::new();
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
        assert!(
            matches.len() <= 4,
            "the pin asserts at phrase_large_table3.h:95"
        );
        tokens.extend(matches);
    }
    tokens
}

/// One phrase-table suggestion and the phrase item it reads.
#[derive(Debug)]
pub(crate) struct Suggestion {
    /// The suggestion's phrase token.
    pub token: u32,
    /// The length of the token's phrase item, or `None` where no item is found.
    pub length: Option<usize>,
    /// The item's text, or `None` where no item is found or its words do not convert.
    pub text: Option<PhraseText>,
}

/// The system and user phrase-table suggestion tokens for `prefix`,
/// merged in the order `_compute_predicted_prefix_candidates` receives
/// them, each with the length and text of its phrase item.
///
/// The loaded-library mask applies to both tables. The tokens are grouped by
/// library nibble ascending, and within a group they keep the UCS-4 walk order
/// and the stored token order within one text.
#[must_use]
pub(crate) fn merged_suggestions(
    dict: &RuntimeDict,
    user: &UserStore,
    prefix: &PhraseText,
) -> Vec<Suggestion> {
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
    // UCS-4 values that cannot be represented by a Rust String. A token whose
    // item is not found keeps its place with no length and no text.
    crate::editor::runtime::merge_suggestion_rows(&system, &user_rows)
        .into_iter()
        .map(|token| {
            let (length, text) = dict
                .token_length_and_text(token)
                .map_or((None, None), |(length, text)| (Some(length), text));
            Suggestion {
                token,
                length,
                text,
            }
        })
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
/// Returns [`PredictError::PartialBigram`] when a gram has a partial item tail.
///
/// # Aborts
///
/// Aborts on a gram too short for its total, and on a gram with no whole item and a
/// non-zero total.
#[expect(clippy::panic_in_result_fn, reason = "the pin asserts here")]
pub(crate) fn predicted_bigram_items(
    user: &UserStore,
    prefixes: &[PhraseToken],
) -> Result<Vec<(u32, u32)>, PredictError> {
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
        assert!(
            crate::dictionary::single_gram::get_total_freq(&merged) == Some(0),
            "the pin asserts at ngram.cpp:70"
        );
    }
    if crate::dictionary::single_gram::get_length(&merged) == 0 {
        return Ok(Vec::new());
    }
    if !(merged.len() - crate::dictionary::single_gram::TOTAL_LEN)
        .is_multiple_of(crate::dictionary::single_gram::ITEM_LEN)
    {
        return Err(PredictError::PartialBigram);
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

/// Appends the readable prefix suggestions, and returns the token of the sole
/// suggestion with no text when it is the only row.
///
/// The pin reads each suggestion's item into one loop-wide `PhraseItem` and ignores
/// a failed read (`pinyin.cpp:2389-2405` at 074a2219). A read succeeds where the item
/// is found, without reading its words (`phrase_index.cpp:180-205`). The length gate
/// then reads the last successful read's length, or the zero length of a fresh item
/// (`phrase_index.h:81-84`): a suggestion whose item is not found passes or fails the
/// gate on that length. A suggestion with no text, because its item is not found or
/// its words do not convert, keeps a NULL string (`:110`, `:1627-1645`,
/// `:2018-2022`). With one row before the duplicate removal, neither the sort nor the
/// removal compares strings (`:2440-2451`), and the pin lists that row with a NULL
/// string. With any other row, including a bigram row already in `into`, the
/// removal's `strcmp` reads the NULL string (`:2053`, `:2082`): the suggestion with
/// no text then adds no row. An
/// unreadable bigram token never adds a row on its own: it passes the bigram length
/// gate only on the length of a readable token that the same walk adds
/// (`:2343-2368`).
fn append_predicted_prefix(
    dict: &RuntimeDict,
    user: &UserStore,
    prefix: &PhraseText,
    into: &mut Vec<Predicted>,
) -> Option<u32> {
    // `m_prefix_len`, the converted word count (`pinyin.cpp:2395`, `:2401`).
    let prefix_len = prefix.outward_words().count();
    if prefix_len == 0 {
        return None;
    }
    let limit = prefix_len.saturating_mul(2).saturating_add(1);
    let mut last_read_length = 0;
    let mut unreadable = UnreadableRows::default();
    // The merge reproduces reduce_tokens: library groups first,
    // then each DBM's UCS-4 byte cursor order. The stable length/score sort
    // preserves this collection order on ties, including user/system ties.
    for Suggestion {
        token,
        length,
        text,
    } in merged_suggestions(dict, user, prefix)
    {
        if let Some(length) = length {
            last_read_length = length;
        }
        if last_read_length > limit {
            continue;
        }
        let Some(text) = text else {
            unreadable.push(token);
            continue;
        };
        let phrase_length = text.phrase_length();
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
    match unreadable {
        UnreadableRows {
            count: 1,
            first: Some(token),
        } if into.is_empty() => Some(token),
        _ => None,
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
        assert!(
            total != 0 || item.source != PredictedSource::Bigram,
            "the pin asserts at pinyin.cpp:1859"
        );
        item.frequency = crate::editor::engine::amplified_frequency(unigram, total, lambda);
    }
}

/// Stably rank predicted rows by phrase length and guarded wrapping frequency
/// (`pinyin.cpp:2440-2445`). Prediction has no pinyin-span key.
fn sort_predicted(items: &mut [Predicted]) {
    crate::editor::engine::rank_by_frequency(items, |row| (row.phrase_length, 0, row.frequency));
}

impl<
    S: std::borrow::BorrowMut<InstanceState>,
    E: std::borrow::BorrowMut<crate::editor::engine::SessionState>,
> InstanceView<'_, S, E>
{
    /// Runs `pinyin_guess_predicted_candidates` (`pinyin.cpp:2411-2451`) after the
    /// caller freed its previous rows: stores the prefix tokens, then calls `publish`
    /// for each predicted row in its final order. `lambda` is the `table.conf` value.
    /// Returns false, with no row published, for a missing prefix or a prefix that
    /// resolves to no token.
    ///
    /// # Errors
    ///
    /// Returns [`PredictError`] when the gram walk refuses. No row is published.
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
    ) -> Result<bool, PredictError> {
        // `_compute_prefixes`' validating `reduce_tokens` (`pinyin.cpp:2424`,
        // `:1415`; `phrase_large_table3.h:95`) asserts on a tail substring with
        // more than four tokens, before the empty check.
        let prefixes = compute_prefixes(&self.dict, prefix);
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
        if let Some(token) = append_predicted_prefix(&self.dict, self.user, prefix, &mut items) {
            // The only row: its score and length are never compared.
            publish(PredictedRow {
                text: None,
                token,
                source: PredictedSource::Prefix,
            });
            return Ok(true);
        }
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
                text: Some(&item.text),
                token: item.token,
                source: item.source,
            });
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
