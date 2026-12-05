//! Prediction candidates from user-bigram successors and prefix suggestions.
//!
//! [`crate::sentence::pinyin_guess_predicted_candidates_with_punctuations`]
//! prepends punctuation rows. Read and select the results through [`crate::candidates`].
//!
//! Reproduces `pinyin_guess_predicted_candidates` (`pinyin.cpp:2411-2451`)
//! and the punctuation prefix of
//! `pinyin_guess_predicted_candidates_with_punctuations` (`:2454-2498`).

use oxpinyin::editor::PredictError;
use std::os::raw::c_char;

use crate::ffi::borrow_or_return;
use crate::state::instance_mut;
use crate::types::PinyinInstance;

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
        && inst.core.candidates().iter().any(|candidate| {
            candidate
                .text_c_str()
                .is_some_and(|text| std::ptr::eq(text.as_ptr(), prefix))
        });
    if borrowed {
        // The no-prefix prediction empties both and adds no row.
        let outcome = inst.core.guess_predicted(None);
        debug_assert!(matches!(outcome, Ok(false)));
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
    let prefix = crate::ffi::prefix_text(
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(prefix) },
    );
    let outcome = inst.core.guess_predicted(prefix.as_ref());
    prediction_answer(outcome)
}

/// Finish prediction after the instance view's last use.
pub(crate) fn prediction_answer(outcome: Result<bool, PredictError>) -> bool {
    match outcome {
        Ok(answer) => answer,
        Err(fault) => {
            match fault {
                PredictError::PartialBigramTail => crate::ffi::log_warning(
                    "pinyin_guess_predicted_candidates: a user bigram value has a partial \
                     item tail (upstream reads past it, ngram.cpp:143)",
                ),
            }
            false
        }
    }
}

#[cfg(test)]
mod tests;
