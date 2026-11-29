//! Shared fixtures for crate tests — the zhuyin twin of
//! `oxpinyin-capi/src/test_support.rs`.

use crate::state::CandidateRow as _;
use std::path::PathBuf;

use crate::state::instance_mut;

use crate::types::ZhuyinInstance;

#[path = "../../tests/support/native_fixture.rs"]
mod native_fixture;
pub(crate) use native_fixture::*;

mod abi;
pub(crate) use abi::*;

#[path = "../../tests/support/c_harness.rs"]
mod c_harness;
pub(crate) use c_harness::*;

/// The text a snapshot row carries, by row index.
///
/// # Safety
///
/// `instance` is a live instance, not NULL: `zhuyin_alloc_instance` returned it and
/// `zhuyin_free_instance` has not freed it.
///
/// Calls are serial across the context, its sibling instances and its iterators: no other call
/// through any of them, and no borrow of their state, overlaps this call (the crate's Serial calls
/// rule).
pub unsafe fn candidate_text(instance: *mut ZhuyinInstance, index: usize) -> String {
    // SAFETY: `instance` is live and was produced by
    // `zhuyin_alloc_instance`; the borrow ends with this function.
    let inst = unsafe { instance_mut(instance) };
    inst.core.candidates()[index]
        .text_str()
        .expect("candidate text is UTF-8")
        .to_owned()
}

/// Hand-built `PhraseIndexLogger` records for the journal-replay tests
#[path = "../../tests/support/c_harness_tests.rs"]
mod tests;
