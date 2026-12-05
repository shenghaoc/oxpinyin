//! Candidate access, selection, and training.
//!
//! Generate candidates with
//! [`zhuyin_guess_candidates_after_cursor`](crate::sentence::zhuyin_guess_candidates_after_cursor)
//! or [`zhuyin_guess_candidates_before_cursor`](crate::sentence::zhuyin_guess_candidates_before_cursor).
//! Read the list with [`zhuyin_get_n_candidate`] and [`zhuyin_get_candidate`],
//! then inspect each row with [`zhuyin_get_candidate_type`] and
//! [`zhuyin_get_candidate_string`]. Select a row with [`zhuyin_choose_candidate`]
//! and train the result with [`zhuyin_train`]. [`zhuyin_clear_constraint`]
//! clears the selection constraint at an offset.
//!
//! The candidate functions use the zhuyin-local four-value
//! [`lookup_candidate_type_t`].
//! Its discriminants differ from the pinyin candidate enum.

use oxpinyin::editor::ZhuyinChoice;
use std::os::raw::c_int;

use crate::ffi::{borrow_or_return, write_if_nonnull};
use crate::state::{CandidateRow as _, candidate_ptr, candidate_ref, instance_mut, instance_ref};
use crate::types::{GChar, GUint, LookupCandidate, ZhuyinInstance, lookup_candidate_type_t};

/// Get the number of candidates.
///
/// # C signature
/// ```c
/// bool zhuyin_get_n_candidate(zhuyin_instance_t * instance, guint * num);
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
pub unsafe extern "C" fn zhuyin_get_n_candidate(
    instance: *mut ZhuyinInstance,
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
/// bool zhuyin_get_candidate(zhuyin_instance_t * instance,
///                           guint index, lookup_candidate_t ** candidate);
/// ```
///
/// A null `instance` returns `false` without writing. Otherwise, the
/// function returns `true` if the row exists and `false` if it is absent.
/// If `candidate` is non-null, the function writes a borrowed pointer to
/// the row, or null if the row is absent (`zhuyin.cpp:1843-1855`).
/// The caller does not free the pointer. See the
/// [crate-level rule for borrowed objects](crate#borrowed-objects).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `candidate` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_candidate(
    instance: *mut ZhuyinInstance,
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
/// bool zhuyin_get_candidate_type(zhuyin_instance_t * instance,
///                                lookup_candidate_t * candidate,
///                                lookup_candidate_type_t * type);
/// ```
///
/// Reads the zhuyin 4-value enum. This is one of the four symbols that must
/// NOT reuse the pinyin 8-value enum: the zhuyin discriminants differ at 3
/// and 4.
///
/// The pin's body never reads the instance (`zhuyin.cpp:1858-1863`): a NULL
/// instance is a defined call there, so it is unused here. A NULL `candidate`
/// is read unconditionally by the pin, so it is an undefined-read
/// site and the guard answers `false`.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `candidate` is a borrowed object and
/// `candidate_type` is an out-parameter. `_instance` is not read.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_candidate_type(
    _instance: *mut ZhuyinInstance,
    candidate: *mut LookupCandidate,
    candidate_type: *mut lookup_candidate_type_t,
) -> bool {
    let cand = borrow_or_return!(candidate, candidate_ref, false);
    let ctype = cand.candidate_type();
    write_if_nonnull!(candidate_type, ctype);
    true
}

/// Get the display string of a candidate.
///
/// # C signature
/// ```c
/// bool zhuyin_get_candidate_string(zhuyin_instance_t * instance,
///                                  lookup_candidate_t * candidate,
///                                  const gchar ** utf8_str);
/// ```
///
/// Out-param `utf8_str` is instance-borrowed (never freed by caller). It is NULL for the
/// sole row whose phrase item cannot be read, as the pin's row keeps its initial NULL
/// string (`zhuyin.cpp:90` at 074a2219).
///
/// The pin's body never reads the instance (`zhuyin.cpp:1865-1870`): a NULL
/// instance is a defined call there, so it is unused here. A NULL `candidate`
/// is read unconditionally by the pin, so it is an undefined-read
/// site and the guard answers `false`.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `candidate` is a borrowed object and `utf8_str`
/// is an out-parameter. `_instance` is not read. The string written to `*utf8_str` belongs to
/// the row's candidate list and lives as long as the row; the caller does not free it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_candidate_string(
    _instance: *mut ZhuyinInstance,
    candidate: *mut LookupCandidate,
    utf8_str: *mut *const GChar,
) -> bool {
    let cand = borrow_or_return!(candidate, candidate_ref, false);
    write_if_nonnull!(
        utf8_str,
        cand.text_c_str()
            .map_or(std::ptr::null(), core::ffi::CStr::as_ptr)
    );
    true
}

/// Choose a candidate at an offset, returning the new cursor position.
///
/// # C signature
/// ```c
/// int zhuyin_choose_candidate(zhuyin_instance_t * instance,
///                             size_t offset, lookup_candidate_t * candidate);
/// ```
///
/// The pin reads the candidate's type, token and bounds and never checks
/// which instance published it (`zhuyin.cpp:1635-1666`). The context,
/// matrix and constraints are the receiving `instance`'s. So does this:
/// the row's scalars are copied out of the handle and everything else is
/// this instance's.
///
/// - `BEST_MATCH_CANDIDATE` answers this instance's `matrix.size() - 1`
///   and leaves the constraints alone (`:1643-1644`): `parsed_len` after a
///   parse that placed a key, and -1 after one that placed none, which
///   leaves the matrix empty (`phonetic_key_matrix.cpp:34-38`). Unlike
///   `pinyin.cpp:2515-2520`, this facade does not diff the chosen row
///   against result 0; `zhuyin_train` always walks result 0
///   (`:1709-1713`).
/// - `NORMAL_CANDIDATE_AFTER_CURSOR` and `NORMAL_CANDIDATE_BEFORE_CURSOR`
///   validate, add the row's token over its bounds against this
///   instance's parse, validate again, and answer the row's own `m_end`
///   or `m_begin` (`:1646-1666`), whether `add_constraint` wrote the span
///   or refused it. The caller's offset takes no part.
/// - No row has another type: the pin gives `ZOMBIE_CANDIDATE` only to a
///   duplicate row that it removes in the same guess (`:1396-1430`).
///
/// Returns -1 for a NULL argument or an engine failure. The handle must be
/// a row of a live instance's published candidate list, valid for the
/// whole call and not used elsewhere during it. Any other pointer is a
/// caller precondition violation, as for the candidate getters.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `candidate` is a
/// borrowed object. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_choose_candidate(
    instance: *mut ZhuyinInstance,
    // The pin returns `offset` only for a kind that no row has (`zhuyin.cpp:1664`).
    _offset: usize,
    candidate: *mut LookupCandidate,
) -> c_int {
    if instance.is_null() || candidate.is_null() {
        return -1;
    }

    // The scalars are copied, and the view ends before any view of
    // `instance`.
    let (key, kind) = {
        // SAFETY: `candidate` is non-null and is a row of a live published
        // list (the export's precondition).
        let row = unsafe { candidate_ref(candidate) };
        (row.key(), row.kind())
    };
    // SAFETY: `instance` is non-null and was produced by
    // `zhuyin_alloc_instance`.
    let mut inst = unsafe { instance_mut(instance) };
    match inst.core.choose_candidate(key, kind) {
        Ok(ZhuyinChoice::Sentence { columns }) => {
            c_int::try_from(columns).map_or(c_int::MAX, |c| c - 1)
        }
        // The row's own `guint16` bound.
        Ok(ZhuyinChoice::Cursor(answer)) => c_int::try_from(answer.get()).unwrap_or(c_int::MAX),
        Err(_) => -1,
    }
}

/// Clear the constraint a prior choose pinned, by offset.
///
/// # C signature
/// ```c
/// bool zhuyin_clear_constraint(zhuyin_instance_t * instance,
///                              size_t offset);
/// ```
///
/// Remove the whole constraint containing the supplied offset. Returns true if removed and false
/// for a null instance, an unconstrained position or an out-of-range position.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle. The serial-calls rule
/// applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_clear_constraint(
    instance: *mut ZhuyinInstance,
    offset: usize,
) -> bool {
    let mut inst = borrow_or_return!(instance, instance_mut, false);
    inst.core
        .clear_constraint(oxpinyin::input::Column::new(offset))
}

/// Train the current sentence.
///
/// # C signature
/// ```c
/// bool zhuyin_train(zhuyin_instance_t * instance);
/// ```
///
/// Train decoded row zero using the current constraints. With no user directory or no decoded
/// rows, training returns false. Observations start only at a forced `OneStep` constraint. After a
/// forced span, the pin's `train_next` rule also trains the next decoded span. A successful call
/// can update no frequencies, for example when no phrase is forced, and it still marks the profile
/// modified, so a later save writes it. Observations already applied can survive a failed training
/// call.
///
/// # Aborts
///
/// Training with a forced phrase or span inconsistent with the current decode or matrix can
/// abort.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle. The serial-calls rule
/// applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_train(instance: *mut ZhuyinInstance) -> bool {
    if instance.is_null() {
        return false;
    }

    // SAFETY: `instance` is non-null and was produced by
    // `zhuyin_alloc_instance`.
    train_answer(unsafe { crate::state::train_instance(instance, 0) })
}

/// `zhuyin_train`'s answer for its training result: a refused over-read is `false`
/// with one warning, and any other refusal is `false`. The library ends at the
/// pin's own training asserts before this runs.
fn train_answer(result: Result<bool, oxpinyin::editor::TrainError>) -> bool {
    match result {
        Ok(trained) => trained,
        Err(oxpinyin::editor::TrainError::PartialBigram) => {
            crate::ffi::log_warning(
                "zhuyin_train: a user bigram value has a partial item tail \
                 (upstream reads past it, ngram.cpp:190)",
            );
            false
        }
        Err(oxpinyin::editor::TrainError::Store) => false,
    }
}

#[cfg(test)]
mod tests;
