//! Candidate access, selection, constraints, and training.
//!
//! [`crate::sentence::pinyin_guess_candidates`] builds candidates for parsed input.
//! [`crate::predict::pinyin_guess_predicted_candidates`] builds prediction rows.
//! [`crate::sentence::pinyin_guess_predicted_candidates_with_punctuations`]
//! adds punctuation rows to predictions.
//!
//! Inspect a list with [`pinyin_get_n_candidate`], [`pinyin_get_candidate`],
//! and [`pinyin_get_candidate_string`]. Select a parsed-input row with
//! [`pinyin_choose_candidate`] or a prediction with [`pinyin_choose_predicted_candidate`].
//! [`pinyin_train`] trains a sentence result.

use std::os::raw::c_int;

use oxpinyin::dictionary::is_user_token;
use oxpinyin::editor::{ChooseError, PinyinChoice};
use oxpinyin::input::Column;

use crate::ffi::{borrow_or_return, write_if_nonnull};
use crate::state::{CandidateRow as _, candidate_ptr, candidate_ref, instance_mut, instance_ref};
use crate::types::{GChar, GUint, LookupCandidate, PinyinInstance, lookup_candidate_type_t};

/// Get the number of candidates.
///
/// # C signature
/// ```c
/// bool pinyin_get_n_candidate(pinyin_instance_t * instance, guint * num);
/// ```
///
/// A null `instance` returns `false` without writing. Otherwise, the
/// function returns `true`. A null `num` skips the write. A non-null `num`
/// receives the candidate count.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `num` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_get_n_candidate(
    instance: *mut PinyinInstance,
    num: *mut GUint,
) -> bool {
    let inst = borrow_or_return!(instance, instance_ref, false);
    write_if_nonnull!(
        num,
        GUint::try_from(inst.core.candidates().len()).unwrap_or(GUint::MAX)
    );
    true
}

/// Get a candidate by index.
///
/// # C signature
/// ```c
/// bool pinyin_get_candidate(pinyin_instance_t * instance,
///                           guint index,
///                           lookup_candidate_t ** candidate);
/// ```
///
/// A null `instance` returns `false` without writing. Otherwise, the
/// function returns `true` if the row exists and `false` if it is absent.
/// If `candidate` is non-null, the function writes a borrowed pointer to
/// the row, or null if the row is absent (`pinyin.cpp:2851-2863`).
/// The caller does not free the pointer. See the
/// [crate-level rule for borrowed objects](crate#borrowed-objects).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `candidate` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_get_candidate(
    instance: *mut PinyinInstance,
    index: GUint,
    candidate: *mut *mut LookupCandidate,
) -> bool {
    let inst = borrow_or_return!(instance, instance_ref, false);
    let idx = index as usize;
    if let Some(cand) = inst.core.candidates().get(idx) {
        write_if_nonnull!(candidate, candidate_ptr(cand));
        true
    } else {
        write_if_nonnull!(candidate, std::ptr::null_mut());
        false
    }
}

/// Get the type of a lookup candidate.
///
/// # C signature
/// ```c
/// bool pinyin_get_candidate_type(pinyin_instance_t * instance,
///                                lookup_candidate_t * candidate,
///                                lookup_candidate_type_t * type);
/// ```
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `candidate` is a borrowed object and
/// `candidate_type` is an out-parameter. `_instance` is not read.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_get_candidate_type(
    _instance: *mut PinyinInstance,
    candidate: *mut LookupCandidate,
    candidate_type: *mut lookup_candidate_type_t,
) -> bool {
    // The pin never reads `instance` (`pinyin.cpp:2866-2871`).
    let cand = borrow_or_return!(candidate, candidate_ref, false);
    let ctype = cand.candidate_type();
    write_if_nonnull!(candidate_type, ctype);
    true
}

/// Get the display string of a candidate.
///
/// # C signature
/// ```c
/// bool pinyin_get_candidate_string(pinyin_instance_t * instance,
///                                  lookup_candidate_t * candidate,
///                                  const gchar ** utf8_str);
/// ```
///
/// Out-param `utf8_str` is instance-borrowed (never freed by caller).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `candidate` is a borrowed object and `utf8_str`
/// is an out-parameter. `_instance` is not read. The string written to `*utf8_str` belongs to
/// the row's candidate list and lives as long as the row; the caller does not free it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_get_candidate_string(
    _instance: *mut PinyinInstance,
    candidate: *mut LookupCandidate,
    utf8_str: *mut *const GChar,
) -> bool {
    // The pin never reads `instance` (`pinyin.cpp:2873-2878`).
    let cand = borrow_or_return!(candidate, candidate_ref, false);
    write_if_nonnull!(utf8_str, cand.text_ptr());
    true
}

/// Get the n-best index of a candidate.
///
/// # C signature
/// ```c
/// bool pinyin_get_candidate_nbest_index(pinyin_instance_t * instance,
///                                       lookup_candidate_t * candidate,
///                                       guint8 * index);
/// ```
///
/// Returns `false` for a null `candidate`. For an `NBEST_MATCH_CANDIDATE`
/// row, returns `true` and writes its stored tail rank to a non-null
/// `index` (`m_nbest_index`, `pinyin.cpp:2880-2886`).
///
/// # Aborts
///
/// The process aborts if `candidate` points to a row of any other type,
/// even if `index` is null (`pinyin.cpp:2883`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `candidate` is a borrowed object and `index` is
/// an out-parameter. `_instance` is not read.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_get_candidate_nbest_index(
    _instance: *mut PinyinInstance,
    candidate: *mut LookupCandidate,
    index: *mut u8,
) -> bool {
    // The pin never reads `instance` (`pinyin.cpp:2880-2886`).
    let cand = borrow_or_return!(candidate, candidate_ref, false);
    // Register row 64, `pinyin.cpp:2883`:
    // `assert(NBEST_MATCH_CANDIDATE == type)`, before `*index` is written.
    if cand.candidate_type() != lookup_candidate_type_t::NBEST_MATCH_CANDIDATE {
        std::process::abort();
    }
    write_if_nonnull!(index, cand.key().nbest_index);
    true
}

/// Check whether a candidate is a user candidate.
///
/// # C signature
/// ```c
/// bool pinyin_is_user_candidate(pinyin_instance_t * instance,
///                               lookup_candidate_t * candidate);
/// ```
///
/// The §3.2 type and nibble test: only a normal or longer row can be a
/// user candidate (`NORMAL_CANDIDATE != type && LONGER_CANDIDATE != type`
/// returns false, `pinyin.cpp:3712-3715`), and its token must live in the
/// [`USER_DICTIONARY`](crate::types::USER_DICTIONARY) sub-index. Network (nibble 6) is not "user" —
/// `if (USER_DICTIONARY != index) return false` (`:3720-3721`). Predicted rows
/// and sentence-level/fallback rows carry no user status even when a
/// predicted prefix token names the user library.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `candidate` is a borrowed object. `_instance`
/// is not read.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_is_user_candidate(
    _instance: *mut PinyinInstance,
    candidate: *mut LookupCandidate,
) -> bool {
    // The pin never reads `instance` (`pinyin.cpp:3712-3724`).
    let cand = borrow_or_return!(candidate, candidate_ref, false);
    if !matches!(
        cand.candidate_type(),
        lookup_candidate_type_t::NORMAL_CANDIDATE | lookup_candidate_type_t::LONGER_CANDIDATE
    ) {
        return false;
    }
    cand.key().token.is_some_and(is_user_token)
}

// pinyin.cpp:3726-3768.
/// Remove a user candidate from the dictionary.
///
/// # C signature
/// ```c
/// bool pinyin_remove_user_candidate(pinyin_instance_t * instance,
///                                   lookup_candidate_t * candidate);
/// ```
///
/// Remove the row's item, pronunciations and associated frequency data from the receiving
/// context. The change requires a separately armed save. A null instance or candidate returns
/// false. A true result from `pinyin_is_user_candidate` can also describe a longer row.
///
/// # Aborts
///
/// Removal requires a normal user-dictionary row. A longer row, another row type, or a token
/// outside the user dictionary aborts. Trying to remove the item after it was already removed
/// can also abort.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `candidate` is a
/// borrowed object. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_remove_user_candidate(
    instance: *mut PinyinInstance,
    candidate: *mut LookupCandidate,
) -> bool {
    if instance.is_null() || candidate.is_null() {
        return false;
    }

    // The row's scalars, copied before any view of `instance`.
    let (key, kind) = {
        // SAFETY: `candidate` is non-null and is a row of a live published
        // list (the export's precondition).
        let row = unsafe { candidate_ref(candidate) };
        (row.key(), row.kind())
    };
    // SAFETY: the candidate reads are complete and the retained owner is now
    // borrowed exclusively for the store mutation.
    let mut inst = unsafe { instance_mut(instance) };
    let removed = match inst.core.remove_user_candidate(key, kind) {
        Ok(removed) => Ok(removed),
        // Register row 64: `assert(NORMAL_CANDIDATE == type)` (`pinyin.cpp:3734`)
        // and `assert(USER_DICTIONARY == index)` (`:3738`).
        Err(ChooseError::PinAssert) => std::process::abort(),
        Err(ChooseError::Failed) => return false,
        Err(ChooseError::Store(error)) => Err(error),
    };
    match removed {
        Ok(oxpinyin::editor::UserCandidateRemoval::NoToken) => false,
        Ok(oxpinyin::editor::UserCandidateRemoval::Removed) => true,
        // Class (b), register row 98: the call's `user_bigram->mask_out`
        // (`pinyin.cpp:3766`) would read past a partial item tail
        // (`ngram.cpp:76-86`). One warning, as before.
        Err(oxpinyin::dictionary::UserStoreError::PartialUserBigramTail) => {
            crate::ffi::log_warning(
                "pinyin_remove_user_candidate: malformed user bigram value \
                 (upstream asserts on a missing total or reads past a partial item; \
                 memory_chunk.h:390, ngram.cpp:76-86)",
            );
            false
        }
        // Register row 81: the phrase item, its phrase-table row
        // (`user_phrase_index.bin`) or one of its indexed readings
        // (`user_pinyin_index.bin`) is missing, and the pin aborts on the
        // matching `assert(ERROR_OK == retval)` (`pinyin.cpp:3743`,
        // `:3750`, `:3759`).
        Ok(oxpinyin::editor::UserCandidateRemoval::MissingItem) => std::process::abort(),
        // Register rows 85, 86 and 87: the call reached
        // `user_bigram->mask_out` (`pinyin.cpp:3766`) over a key that is not
        // a token (`ngram_bdb.cpp:199`), a gram too short for its total
        // (`memory_chunk.h:390`) or a gram the mask leaves with a residual
        // total (`ngram.cpp:70`), and the pin's assert dies.
        Err(
            oxpinyin::dictionary::UserStoreError::NonTokenUserBigramKey
            | oxpinyin::dictionary::UserStoreError::ShortUserBigramValue
            | oxpinyin::dictionary::UserStoreError::ResidualUserBigramGram
            | oxpinyin::dictionary::UserStoreError::UserReadingRemoval,
        ) => std::process::abort(),
        // A store failure the pin has no counterpart for.
        Err(
            oxpinyin::dictionary::UserStoreError::Io(_)
            | oxpinyin::dictionary::UserStoreError::Store(_)
            | oxpinyin::dictionary::UserStoreError::InvalidPhrase
            | oxpinyin::dictionary::UserStoreError::Persistence
            | oxpinyin::dictionary::UserStoreError::SaveRemapFailed
            | oxpinyin::dictionary::UserStoreError::SaveTooLarge
            | oxpinyin::dictionary::UserStoreError::UnigramTotalOverflow
            | oxpinyin::dictionary::UserStoreError::OverlongIndexKey
            | oxpinyin::dictionary::UserStoreError::LibraryLoop(_)
            | oxpinyin::dictionary::UserStoreError::TrainingSetFreqMiss
            | oxpinyin::dictionary::UserStoreError::SessionSeed
            | oxpinyin::dictionary::UserStoreError::FailedUserBigramStore,
        ) => {
            crate::ffi::log_warning("pinyin_remove_user_candidate: the user store failed");
            false
        }
    }
}

// pinyin.cpp:2501-2588, phonetic_key_matrix.cpp:34-38, pinyin.cpp:2523-2531.
/// Choose a candidate at an offset, returning the new cursor position.
///
/// # C signature
/// ```c
/// int pinyin_choose_candidate(pinyin_instance_t * instance,
///                             size_t offset,
///                             lookup_candidate_t * candidate);
/// ```
///
/// Apply the supplied row to the receiving instance. A null argument or engine failure returns
/// -1. For a normal row, the result is the supplied offset plus the accepted constraint length,
/// or the original offset on refusal. Pass the same offset used to guess the row. An addon row
/// promotes its item and becomes a normal row. The receiving context must contain the addon item
/// and its destination library. An n-best row applies the differences from row zero and returns
/// the last matrix offset. A longer row, or a selection with sentence candidates disabled,
/// trains only the unigram and returns 1 on success or 0 on frequency overflow. These frequency
/// changes require a separately armed save. Normal selection defers bigram training to
/// `pinyin_train`.
///
/// # Aborts
///
/// A predicted bigram or prefix row aborts. Choosing an n-best row aborts if its required result is absent or a
/// differing constraint span cannot be applied. A nonzero offset aborts when the selection
/// reaches the unigram-only path with sentence candidates disabled.
///
/// A phrase write aborts if clearing its span reaches a continuation whose head is gone.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `candidate` is a
/// borrowed object. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_choose_candidate(
    instance: *mut PinyinInstance,
    offset: usize,
    candidate: *mut LookupCandidate,
) -> c_int {
    if instance.is_null() || candidate.is_null() {
        return -1;
    }

    // The row's scalars, copied so that no view of the row is live during
    // the view of `instance`.
    let (key, kind) = {
        // SAFETY: `candidate` is non-null and is a row of a live published
        // list (the export's precondition).
        let row = unsafe { candidate_ref(candidate) };
        (row.key(), row.kind())
    };
    let (chosen, columns) = {
        // SAFETY: `instance` is non-null and was produced by
        // `pinyin_alloc_instance`; no view of the row is live.
        let mut inst = unsafe { instance_mut(instance) };
        let chosen = inst
            .core
            .choose_candidate(Column::from_abi(offset), key, kind);
        (chosen, inst.core.pin_matrix_columns())
    };
    if let Some(rewrite) = chosen.rewrite {
        // The pin rewrites the row that it was given (`pinyin.cpp:2561-2562`),
        // which can be a row of another instance.
        // SAFETY: the view of `instance` has ended. A choose does not rebuild
        // or free a candidate list, so the row is where the caller's pointer
        // found it. The row is reached only through this shared view, and its
        // kind and token are cells.
        unsafe { candidate_ref(candidate) }.apply(rewrite);
    }
    match chosen.choice {
        // Register row 64, `pinyin.cpp:2507`: a predicted bigram or prefix row.
        // `:2517-2518`: an n-best result that this instance does not hold.
        // Register row 45, `:2566`: a nonzero offset on the unigram-only leg.
        Err(ChooseError::PinAssert) => std::process::abort(),
        Err(ChooseError::Failed | ChooseError::Store(_)) => -1,
        // `matrix.size() - 1` (`pinyin.cpp:2520`).
        Ok(PinyinChoice::Sentence) => {
            c_int::try_from(columns).map_or(c_int::MAX, |columns| columns - 1)
        }
        Ok(PinyinChoice::Unigram(trained)) => c_int::from(trained),
        // The pin answers the caller's choose offset plus the length that
        // `add_constraint` wrote (`pinyin.cpp:2582-2590`), whatever offset
        // the caller passes.
        Ok(PinyinChoice::Span(len)) => choose_answer(offset, len),
    }
}

/// `return offset + len;` (`pinyin.cpp:2588`): `len` is the `guint8` the
/// span length is stored in (`:2582`), so it wraps at 256, and the
/// `size_t` sum converts to `int`, which GCC reduces modulo 2^32 (its
/// documented implementation-defined conversion to a narrower signed
/// type).
fn choose_answer(offset: usize, span_len: usize) -> c_int {
    let len = usize::from(span_len as u8);
    offset.wrapping_add(len) as u32 as c_int
}

// pinyin.cpp:2641-2647, pinyin.h:585-593.
/// Clear the constraint a prior choose pinned, by offset.
///
/// # C signature
/// ```c
/// bool pinyin_clear_constraint(pinyin_instance_t * instance,
///                              size_t offset);
/// ```
///
/// Remove the whole constraint containing the supplied offset. Returns true if removed and false
/// for a null instance, an unconstrained position or an out-of-range position.
///
/// # Aborts
///
/// The offset reaches a continuation whose head is gone.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle. The serial-calls rule
/// applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_clear_constraint(
    instance: *mut PinyinInstance,
    offset: usize,
) -> bool {
    let mut inst = borrow_or_return!(instance, instance_mut, false);
    inst.core
        .clear_abi_constraint(oxpinyin::input::Column::from_abi(offset))
}

// pinyin.cpp:1711-1740, pinyin.cpp:2591-2640.
/// Choose a predicted candidate.
///
/// # C signature
/// ```c
/// bool pinyin_choose_predicted_candidate(pinyin_instance_t * instance,
///                                        lookup_candidate_t * candidate);
/// ```
///
/// A punctuation row succeeds without training. A prefix row updates the receiving context's
/// unigram. A bigram row also updates the transition from the receiving instance's prefix
/// predecessor. The unigram increment is 483 and the transition increment is 69. A missing
/// prefix item can still yield true, and a loaded sub-index can receive the aggregate increment.
/// Null arguments, unigram overflow or a store failure can return false. These changes require a
/// separately armed save.
///
/// # Aborts
///
/// Passing a row other than a predicted prefix, bigram or punctuation row aborts
/// (`pinyin.cpp:2593`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `candidate` is a
/// borrowed object. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_choose_predicted_candidate(
    instance: *mut PinyinInstance,
    candidate: *mut LookupCandidate,
) -> bool {
    if instance.is_null() || candidate.is_null() {
        return false;
    }

    // The row's scalars, copied before any view of `instance`.
    let (key, kind) = {
        // SAFETY: `candidate` is non-null and is a row of a live published
        // list (the export's precondition).
        let row = unsafe { candidate_ref(candidate) };
        (row.key(), row.kind())
    };
    // SAFETY: `instance` is non-null and was produced by
    // `pinyin_alloc_instance`; the candidate view has ended, and the retained
    // owner is exclusively borrowed for the prediction training write.
    let mut inst = unsafe { instance_mut(instance) };
    {
        let error = match inst.core.choose_predicted_candidate(key, kind) {
            Ok(trained) => return trained,
            // Register row 64, `pinyin.cpp:2593`: only the three predicted row
            // types are chosen here; the pin asserts on any other.
            Err(ChooseError::PinAssert) => std::process::abort(),
            Err(ChooseError::Failed) => return false,
            Err(ChooseError::Store(error)) => error,
        };
        match error {
            // Register row 85, `pinyin.cpp:2630` through `memory_chunk.h:390`:
            // after the in-memory unigram add (`pinyin.cpp:2609-2612`) the pin loads
            // the predecessor's gram, one too short for its total, and
            // `get_total_freq`'s assert dies.
            oxpinyin::dictionary::UserStoreError::ShortUserBigramValue => std::process::abort(),
            // Class (b), register row 100: a partial item tail is read past
            // by `get_freq`/`insert_freq` (`ngram.cpp:241`, `:190`). Nothing
            // changed; one warning, as before.
            oxpinyin::dictionary::UserStoreError::PartialUserBigramTail => {
                crate::ffi::log_warning(
                    "pinyin_choose_predicted_candidate: a user bigram value has a partial \
                     item tail (upstream reads past it, ngram.cpp:190)",
                );
                false
            }
            oxpinyin::dictionary::UserStoreError::Io(_)
            | oxpinyin::dictionary::UserStoreError::Store(_)
            | oxpinyin::dictionary::UserStoreError::InvalidPhrase
            | oxpinyin::dictionary::UserStoreError::Persistence
            | oxpinyin::dictionary::UserStoreError::SaveRemapFailed
            | oxpinyin::dictionary::UserStoreError::SaveTooLarge
            | oxpinyin::dictionary::UserStoreError::UnigramTotalOverflow
            | oxpinyin::dictionary::UserStoreError::OverlongIndexKey
            | oxpinyin::dictionary::UserStoreError::NonTokenUserBigramKey
            | oxpinyin::dictionary::UserStoreError::ResidualUserBigramGram
            | oxpinyin::dictionary::UserStoreError::LibraryLoop(_)
            | oxpinyin::dictionary::UserStoreError::TrainingSetFreqMiss
            | oxpinyin::dictionary::UserStoreError::UserReadingRemoval
            | oxpinyin::dictionary::UserStoreError::SessionSeed
            | oxpinyin::dictionary::UserStoreError::FailedUserBigramStore => false,
        }
    }
}

// pinyin.cpp:2684, phonetic_lookup.h:868, storage/phonetic_key_matrix.cpp:661, phonetic_lookup.h:884.
/// Train the current sentence with the given n-best index.
///
/// # C signature
/// ```c
/// bool pinyin_train(pinyin_instance_t * instance, guint8 index);
/// ```
///
/// Train decoded row `index` using the current constraints. With no user directory or no decoded
/// rows, training returns false. Observations start only at a forced `OneStep` constraint. After a
/// forced span, the pin's `train_next` rule also trains the next decoded span. A successful call
/// can update no frequencies, for example when no phrase is forced, and it still marks the profile
/// modified, so a later save writes it. Observations already applied can survive a failed training
/// call.
///
/// # Aborts
///
/// Training with a forced phrase or span inconsistent with the current decode or matrix can
/// abort. An index outside a nonempty result set aborts after the user-directory check.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle. The serial-calls rule
/// applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_train(instance: *mut PinyinInstance, index: u8) -> bool {
    if instance.is_null() {
        return false;
    }

    // SAFETY: `instance` is non-null and was produced by
    // `pinyin_alloc_instance`.
    train_answer(unsafe { crate::state::train_instance(instance, index) })
}

/// `pinyin_train`'s answer for its training result: the process aborts where the
/// pin dies, and a refused over-read is `false` with one warning. The pin's own
/// training aborts — the supplied n-best index included (074a2219
/// `pinyin.cpp:2684`) — terminate in the engine before this runs.
fn train_answer(result: Result<bool, oxpinyin::conversion::EngineError>) -> bool {
    use oxpinyin::abi::TrainingRefusal;
    match oxpinyin::abi::training_answer(result) {
        Ok(trained) => trained,
        Err(TrainingRefusal::Abort) => std::process::abort(),
        Err(TrainingRefusal::PartialBigram) => {
            crate::ffi::log_warning(
                "pinyin_train: a user bigram value has a partial item tail \
                 (upstream reads past it, ngram.cpp:190)",
            );
            false
        }
    }
}

#[cfg(test)]
mod tests;

/// Whether [`pinyin_choose_candidate`] with the same arguments reaches one
/// of the pin's asserts, in the pin's order: a predicted row
/// (`pinyin.cpp:2507`); for an `NBEST_MATCH_CANDIDATE` row, a result this
/// instance does not hold (`:2517-2518`) or a differing phrase whose
/// constraint write answers zero (`phonetic_lookup.cpp:203`), the facade's
/// [`oxpinyin::__internal::nbest_choose_aborts`]; a nonzero
/// `offset` under `SORT_WITHOUT_SENTENCE_CANDIDATE` (`pinyin.cpp:2566`), which a
/// `LONGER_CANDIDATE` row does not reach. Reads only. For the in-tree fuzz
/// harness, which skips such a call: not in `pinyin.h`, a Rust function
/// compiled only with `--cfg fuzzing` and never into the shipped artifact.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `candidate` is a
/// borrowed object. The serial-calls rule applies.
#[cfg(fuzzing)]
#[must_use]
pub unsafe fn oxpinyin_choose_aborts(
    instance: *mut PinyinInstance,
    offset: usize,
    candidate: *mut LookupCandidate,
) -> bool {
    if instance.is_null() || candidate.is_null() {
        return false;
    }
    let (key, kind) = {
        // SAFETY: `candidate` is non-null and is a row of a live published
        // list (the export's precondition). The shared view ends here, before
        // any view of `instance`.
        let row = unsafe { candidate_ref(candidate) };
        (row.key(), row.kind())
    };
    // SAFETY: `instance` is non-null and was produced by
    // `pinyin_alloc_instance`.
    let inst = unsafe { instance_ref(instance) };
    use oxpinyin::editor::PinyinCandidateKind as Kind;
    match kind {
        Kind::PredictedBigram | Kind::PredictedPrefix => true,
        Kind::NbestMatch => oxpinyin::__internal::nbest_choose_aborts(&inst.core, key.nbest_index),
        Kind::Longer => false,
        Kind::Normal | Kind::PredictedPunctuation | Kind::Addon => {
            offset != 0 && oxpinyin::__internal::sorts_without_sentence_candidate(&inst.core)
        }
    }
}

/// Whether [`pinyin_train`] of row `index` terminates at one of the pin's
/// own training asserts that a C API call can reach: the index past the
/// results, a stale forced phrase or a stale span.
/// The library's [`oxpinyin::__internal::train_aborts`]: the checks
/// `pinyin_train`'s walk makes, in its order, without training. The store's
/// own aborts need a planted user bigram. Reads only. For the in-tree fuzz harness, which skips
/// such a call: not in `pinyin.h`, a Rust function compiled only with
/// `--cfg fuzzing` and never into the shipped artifact.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle. The serial-calls rule
/// applies.
#[cfg(fuzzing)]
#[must_use]
pub unsafe fn oxpinyin_train_aborts(instance: *mut PinyinInstance, index: u8) -> bool {
    let inst = borrow_or_return!(instance, crate::state::instance_ref, false);
    oxpinyin::__internal::train_aborts(&inst.core, index)
}
