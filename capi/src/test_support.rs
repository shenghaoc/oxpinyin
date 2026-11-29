//! Shared fixtures for crate tests.

#![expect(
    clippy::undocumented_unsafe_blocks,
    reason = "each call passes handles and buffers from this test's own fixture, under the contract in the function's # Safety section"
)]

use crate::dict::pinyin_token_add_unigram_frequency;
use crate::state::CandidateRow as _;

use crate::state::instance_ref;

#[path = "../../tests/support/native_fixture.rs"]
mod native_fixture;
pub(crate) use native_fixture::*;

mod abi;
pub(crate) use abi::*;

#[path = "../../tests/support/c_harness.rs"]
mod c_harness;
pub(crate) use c_harness::*;

use crate::candidates::pinyin_get_candidate;

use crate::types::{LookupCandidate, PinyinContext, PinyinInstance};

// Oxpinyin retains the owner for a surviving instance. This is a safety
// contract, not a pin oracle: the returned public handle keeps its identity
// but is no longer live and must not be dereferenced.
/// # Safety
///
/// `context` is NULL or a live context: `pinyin_init` returned it and `pinyin_fini` has not taken
/// it.
///
/// `instance` is a live instance, not NULL: `pinyin_alloc_instance` returned it and
/// `pinyin_free_instance` has not freed it.
///
/// `instance` belongs to `context`, and the caller does not use `context` after the call.
///
/// Calls are serial across the context, its sibling instances and its iterators: no other call
/// through any of them, and no borrow of their state, overlaps this call (the crate's Serial calls
/// rule).
pub(crate) unsafe fn finalize_public_context(
    context: *mut PinyinContext,
    instance: *mut PinyinInstance,
) {
    assert_eq!(
        unsafe { crate::instance::pinyin_get_context(instance) },
        context
    );
    unsafe { crate::context::pinyin_fini(context) };
    assert!(!crate::live::is_live(context));
    assert_eq!(
        unsafe { crate::instance::pinyin_get_context(instance) },
        context
    );
}

#[path = "../../tests/support/c_harness_tests.rs"]
mod tests;

/// The token snapshotted on the candidate pointer.
///
/// # Safety
///
/// `instance` is a live instance, not NULL: `pinyin_alloc_instance` returned it and
/// `pinyin_free_instance` has not freed it.
///
/// `cand` is NULL or a row that `pinyin_get_candidate` answered from the current candidate list of
/// a live instance.
///
/// Calls are serial across the context, its sibling instances and its iterators: no other call
/// through any of them, and no borrow of their state, overlaps this call (the crate's Serial calls
/// rule).
pub unsafe fn token_of(instance: *mut PinyinInstance, cand: *mut LookupCandidate) -> u32 {
    // SAFETY: `cand` was produced by `pinyin_get_candidate` on `instance`
    // and no later guess invalidated the snapshot.
    let inst = unsafe { instance_ref(instance) };
    inst.core
        .candidates()
        .iter()
        .find(|c| std::ptr::eq(*c, cand.cast::<crate::state::CapiCandidate>()))
        .and_then(|c| c.key().token)
        .expect("a phrase candidate carries its token")
}

/// Adds the negation of the loaded facade total to token 0x01000001, so
/// the total the model divides by wraps to zero.
///
/// # Safety
///
/// `instance` is a live instance, not NULL: `pinyin_alloc_instance` returned it and
/// `pinyin_free_instance` has not freed it.
///
/// Calls are serial across the context, its sibling instances and its iterators: no other call
/// through any of them, and no borrow of their state, overlaps this call (the crate's Serial calls
/// rule).
pub unsafe fn wrap_facade_total_to_zero(instance: *mut PinyinInstance) {
    // SAFETY: `instance` is a live `pinyin_alloc_instance` handle.
    let total = unsafe { unigram_total(instance) };
    let total = u32::try_from(total).expect("a guint32 total");
    assert!(unsafe {
        pinyin_token_add_unigram_frequency(instance, 0x0100_0001, total.wrapping_neg())
    });
    // SAFETY: as above.
    let after = unsafe { unigram_total(instance) };
    assert_eq!(after, 0, "the facade total wraps to zero");
}

/// The total of the unigram frequencies that the model of `instance` divides by.
///
/// # Safety
///
/// As [`wrap_facade_total_to_zero`].
pub(crate) unsafe fn unigram_total(instance: *mut PinyinInstance) -> u64 {
    // SAFETY: the instance is live and no other borrow of its context overlaps this read.
    oxpinyin::__internal::unigram_total(
        &unsafe { crate::state::instance_context_mut(instance) }.core,
    )
}

/// Whether the profile of `instance` changed since the last save.
///
/// # Safety
///
/// As [`wrap_facade_total_to_zero`].
pub(crate) unsafe fn is_modified(instance: *mut PinyinInstance) -> bool {
    // SAFETY: the instance is live and no other borrow of its context overlaps this read.
    oxpinyin::__internal::is_modified(&unsafe { crate::state::instance_context_mut(instance) }.core)
}

pub(crate) fn ucs4(text: &str) -> Vec<u8> {
    text.chars()
        .flat_map(|ch| u32::from(ch).to_le_bytes())
        .collect()
}

#[cfg(feature = "tkrzw")]
#[path = "../../tests/common/contract_data.rs"]
pub(crate) mod contract_data;

use crate::types::lookup_candidate_type_t;
use std::ptr;

/// Raises the stored user bigram of `word` after the last token of `prefix` by one
/// training step, through the session method that `pinyin_choose_predicted_candidate`
/// calls for a bigram row (`pinyin.cpp:2591-2640`). The call leaves the prediction of
/// `prefix` in the instance and raises the unigram of `word` too.
///
/// # Safety
///
/// As [`wrap_facade_total_to_zero`].
pub(crate) unsafe fn train_predicted_bigram(
    instance: *mut PinyinInstance,
    prefix: &str,
    word: u32,
) {
    let prefix = cstr(prefix);
    assert!(unsafe {
        crate::predict::pinyin_guess_predicted_candidates(instance, prefix.as_ptr())
    });
    // SAFETY: the instance is live and no other borrow of it overlaps this call.
    let mut inst = unsafe { crate::state::instance_mut(instance) };
    let key = oxpinyin::editor::CandidateKey {
        token: Some(word),
        begin: oxpinyin::input::Column::new(0),
        end: oxpinyin::input::Column::new(0),
        nbest_index: 0,
    };
    assert!(matches!(
        inst.core.choose_predicted_candidate(
            key,
            oxpinyin::editor::PinyinCandidateKind::PredictedBigram
        ),
        Ok(true)
    ));
}

/// The first snapshot row of `kind`, with its token.
///
/// # Safety
///
/// `instance` is a live instance, not NULL: `pinyin_alloc_instance` returned it and
/// `pinyin_free_instance` has not freed it.
///
/// Calls are serial across the context, its sibling instances and its iterators: no other call
/// through any of them, and no borrow of their state, overlaps this call (the crate's Serial calls
/// rule).
pub(crate) unsafe fn predicted_row(
    instance: *mut PinyinInstance,
    kind: lookup_candidate_type_t,
) -> (*mut LookupCandidate, u32) {
    // SAFETY: `instance` is a live `pinyin_alloc_instance` handle.
    let inst = unsafe { instance_ref(instance) };
    let index = inst
        .core
        .candidates()
        .iter()
        .position(|c| c.candidate_type() == kind && c.key().token.is_some())
        .expect("the prediction holds a row of this kind");
    let mut cand: *mut LookupCandidate = ptr::null_mut();
    assert!(unsafe {
        pinyin_get_candidate(
            instance,
            u32::try_from(index).expect("small candidate index"),
            &raw mut cand,
        )
    });
    // SAFETY: `instance` meets this function's `# Safety` contract; `cand` is a row of a live
    // instance's current list, and no call since has rebuilt that list; only this thread calls into
    // them.
    (cand, unsafe { token_of(instance, cand) })
}
