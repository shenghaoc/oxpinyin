//! Prediction candidates from user-bigram successors and prefix suggestions.
//!
//! [`crate::sentence::pinyin_guess_predicted_candidates_with_punctuations`]
//! prepends punctuation rows. Read and select the results through [`crate::candidates`].
//!
//! Reproduces `pinyin_guess_predicted_candidates` (`pinyin.cpp:2411-2451`)
//! and the punctuation prefix of
//! `pinyin_guess_predicted_candidates_with_punctuations` (`:2454-2498`).

use oxpinyin::abi::phrase_text_bytes;
use oxpinyin::dictionary::PhraseText;
use oxpinyin::editor::{PredictedSource, PredictionFault};
use std::cell::Cell;
use std::os::raw::c_char;

use crate::ffi::borrow_or_return;
use crate::state::{CapiCandidate, instance_mut};
use crate::types::{PinyinInstance, lookup_candidate_type_t};

/// Fill the candidate snapshot, returning false for a missing prefix.
///
/// A refused gram walk returns a warning for the entry point to
/// emit after releasing the instance view.
fn guess_predicted_result(
    inst: &mut crate::state::CapiInstanceMut<'_>,
    prefix: Option<&PhraseText>,
) -> Result<bool, PredictionFault> {
    // Prediction frees the previous list first (074a2219 pinyin.cpp:2420).
    // Its rows carry the pin's default span, `m_begin = m_end = 0`
    // (`pinyin.cpp:114`).
    inst.state.candidates.clear();
    let lambda = inst.state.predicted_lambda;
    let candidates = &mut inst.state.candidates;
    inst.core.guess_predicted(prefix, lambda, |row| {
        let bytes = phrase_text_bytes(row.text);
        let Some(text) = candidates.intern(&bytes) else {
            return;
        };
        let candidate_type = match row.source {
            PredictedSource::Bigram => lookup_candidate_type_t::PREDICTED_BIGRAM_CANDIDATE,
            PredictedSource::Prefix => lookup_candidate_type_t::PREDICTED_PREFIX_CANDIDATE,
        };
        candidates.push(CapiCandidate {
            text,
            text_ptr: std::ptr::null(),
            type_tag: Cell::new(candidate_type.tag()),
            nbest_index: 0,
            token: Cell::new(Some(row.token)),
            begin: 0,
            end: 0,
        });
    })
}

/// Whether `prefix` is one of the instance's own candidate strings; if so,
/// empties the candidates and prediction prefixes without reading it.
///
/// At 074a2219, `pinyin_guess_predicted_candidates` frees that string in
/// `_free_candidates` and empties `m_prefixes` before `_compute_prefixes`
/// reads it (`pinyin.cpp:1335-1344`, `:2420-2424`). The contract keeps
/// the defined part and the stable no-prefix outcome, by pointer identity;
/// the punctuation entry reaches the same call first (`:2459`), register
/// entry "Aliased prediction prefix use-after-free".
pub(crate) fn clear_borrowed_prefix(
    inst: &mut crate::state::CapiInstanceMut<'_>,
    prefix: *const c_char,
) -> bool {
    let borrowed = !prefix.is_null()
        && inst
            .state
            .candidates
            .iter()
            .any(|candidate| std::ptr::eq(candidate.text_ptr, prefix));
    if borrowed {
        inst.state.candidates.clear();
        inst.core.clear_candidate_prefixes();
    }
    borrowed
}

// pinyin.cpp:2411-2452.
/// Guess predicted candidates for a prefix (plain variant).
///
/// # C signature
/// ```c
/// bool pinyin_guess_predicted_candidates(pinyin_instance_t * instance,
///                                        const char * prefix);
/// ```
///
/// Replace the candidate list using phrase-table suffixes of the prefix. Returns false if no
/// suffix matches. A null instance or refused user-bigram lookup returns false. Supply a prefix
/// that remains valid when the old candidate list is cleared (`pinyin.cpp:2420-2426,2459`).
///
/// # Aborts
///
/// A suffix of the prefix that resolves to more than four tokens aborts (`phrase_large_table3.h:95`).
/// Scoring a predicted bigram candidate aborts if the live phrase-index total frequency is zero
/// (`pinyin.cpp:1855-1859`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `prefix` is a
/// string. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_guess_predicted_candidates(
    instance: *mut PinyinInstance,
    prefix: *const c_char,
) -> bool {
    let mut inst = borrow_or_return!(instance, instance_mut, false);
    if clear_borrowed_prefix(&mut inst, prefix) {
        return false;
    }
    let prefix = oxpinyin::abi::prefix_text(
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(prefix) },
    );
    let outcome = guess_predicted_result(&mut inst, prefix.as_ref());
    prediction_answer(outcome)
}

///
/// Upstream returns `true` after the prepend, even when the prefix matched
/// no phrase-table suffix. The scorer's zero-total assert aborts before
/// prepending, as the pin's does.
pub(crate) fn guess_predicted_with_punctuations(
    inst: &mut crate::state::CapiInstanceMut<'_>,
    prefix: Option<&PhraseText>,
) -> Result<bool, PredictionFault> {
    guess_predicted_result(inst, prefix)?;
    // The pin walks `m_prefixes` as the prediction left it (`pinyin.cpp:2463`).
    prepend_punctuations(inst);
    Ok(true)
}

/// Finish prediction after the instance view's last use.
pub(crate) fn prediction_answer(outcome: Result<bool, PredictionFault>) -> bool {
    match outcome {
        Ok(answer) => answer,
        Err(fault) => {
            crate::ffi::log_warning(fault.warning());
            false
        }
    }
}

/// Prepends the punctuations of each prefix token, in prefix order then
/// table order, keeping the first of equal strings (`pinyin.cpp:2468-2494`
/// at 074a2219). The pin's `g_strv_contains` compares C strings with
/// `g_str_equal`; `phrase_text_bytes` is that string, so equal bytes are
/// the test. Existing candidates take no part, and the reverse
/// `g_array_prepend_val` leaves the punctuations first in this order.
fn prepend_punctuations(inst: &mut crate::state::CapiInstanceMut<'_>) {
    let puncts = inst.core.prefix_punctuations();
    if puncts.is_empty() {
        return;
    }
    let rest = inst.state.candidates.take();
    for text in puncts {
        let Some(text) = inst.state.candidates.intern(&text) else {
            continue;
        };
        inst.state.candidates.push(CapiCandidate {
            text,
            text_ptr: std::ptr::null(),
            type_tag: Cell::new(lookup_candidate_type_t::PREDICTED_PUNCTUATION_CANDIDATE.tag()),
            nbest_index: 0,
            token: Cell::new(None),
            begin: 0,
            end: 0,
        });
    }
    inst.state.candidates.append(rest);
}

#[cfg(test)]
mod tests;
