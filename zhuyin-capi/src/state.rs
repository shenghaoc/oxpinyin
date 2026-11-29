//! Real backing state behind the opaque C handles.
//!
//! `CapiContext` lives behind `zhuyin_context_t *` and `CapiInstance`
//! behind `zhuyin_instance_t *`. The opaque `#[repr(C)]` types in
//! [`crate::types`] represent the opaque handles declared by the C header.
//!
//! The orchestration half of both structs — the runtime assembly, the
//! user store, the option word and schemes, the parse-mode state machine,
//! the re-anchored window — lives in [`oxpinyin::editor`]'s
//! `Context`/`Instance`, shared with the pinyin facade; this file
//! keeps only the zhuyin-facing shell: the ABI
//! key slots, the `CString` candidate snapshot (with the zhuyin-local
//! 4-value candidate-type enum), and this facade's distinguishing
//! seeds and sentence-row display law.

use oxpinyin::editor::{Context, Instance, OpenError, Session, Zhuyin};
use std::path::Path;
use std::{cell::UnsafeCell, rc::Rc};

use crate::types::{LookupCandidate, ZhuyinContext, ZhuyinInstance};

/// State behind `zhuyin_context_t *`.
pub(crate) struct CapiContext {
    /// The shared orchestration half: assembly, user store, layered
    /// configuration, the option word and the schemes.
    pub(crate) core: Context<Zhuyin>,
}

impl CapiContext {
    /// Opens a context the way `zhuyin_init` does: system tables plus the
    /// optional user dir, health-checked, with `USE_TONE | FORCE_TONE` as
    /// the seeding option word.
    /// Opens a context; the failure is kept for `zhuyin_init`'s log line.
    pub(crate) fn try_open(system_dir: &Path, user_dir: Option<&Path>) -> Result<Self, OpenError> {
        Ok(Self {
            core: Context::open(system_dir, user_dir)?,
        })
    }

    pub(crate) fn alloc_instance(owner: ContextOwner) -> CapiInstance {
        // The zhuyin flavour's law: every BEST_MATCH row comes from
        // `zhuyin_get_sentence` (always the 1-best), the lists sort with
        // `compare_item_with_length_and_frequency` (`zhuyin.cpp:1129-1144`),
        // and the trellis is `PhoneticLookup<1, 1>` (`zhuyin.cpp:50`).
        CapiInstance {
            owner,
            core: Instance::default(),
            state: CapiInstanceState {
                candidates: oxpinyin::conversion::CandidateSnapshot::new(),
            },
        }
    }
}

// ── Instance ────────────────────────────────────────────────────────────

/// One snapshotted candidate, stored inside `CapiInstance` so that
/// `lookup_candidate_t *` can borrow into it across C calls.
///
/// Sized to need, as the pinyin facade's row is: the text lives in the
/// instance's [`CandidateSnapshot`](oxpinyin::conversion::CandidateSnapshot)
/// buffer and the counts are `u32`. It carries only what this facade's
/// getters and its choose read: the pin's choose reads the row's own
/// `m_begin`, `m_end` and `m_token` (`zhuyin.cpp:1646-1666` at 074a2219),
/// on whichever instance a caller passes it to.
pub(crate) struct CapiCandidate {
    /// The row's string in the snapshot's packed text buffer.
    pub(crate) text: oxpinyin::conversion::TextSpan,
    /// The pointer `zhuyin_get_candidate_string` answers — from the row
    /// alone, as the pin reads only the candidate there — kept current by
    /// the snapshot.
    pub(crate) text_ptr: *const std::ffi::c_char,
    pub(crate) candidate_type: crate::types::lookup_candidate_type_t,
    /// Where the candidate's span starts, in original input coordinates —
    /// upstream's `guint16 m_begin` (`zhuyin.cpp:83` at the pin), which
    /// `zhuyin_choose_candidate` answers as the new cursor for a
    /// before-cursor row (`:1660`).
    pub(crate) span_begin: u16,
    /// Original `guint16 m_end` (`zhuyin.cpp:84`), the after-cursor answer,
    /// also returned when reparsing makes the span refuse.
    pub(crate) span_end: u16,
    /// The row's scoring token, `m_token`, which a choose forces.
    pub(crate) token: Option<oxpinyin::dictionary::PhraseToken>,
}

// The row width the doc above claims; a field that grows it shows up here.
#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<CapiCandidate>() == 32);

#[cfg(test)]
impl CapiCandidate {
    /// The row's string, for the in-crate tests.
    pub(crate) fn text_str(&self) -> Result<&str, std::str::Utf8Error> {
        if self.text_ptr.is_null() {
            return Ok("");
        }
        // SAFETY: a pushed row's pointer addresses its NUL-terminated string
        // inside the owning snapshot's buffer, which outlives the row and
        // is re-pointed whenever that buffer moves.
        unsafe { std::ffi::CStr::from_ptr(self.text_ptr) }.to_str()
    }
}

impl oxpinyin::conversion::SnapshotRow for CapiCandidate {
    fn text_span(&self) -> oxpinyin::conversion::TextSpan {
        self.text
    }

    fn set_text(&mut self, span: oxpinyin::conversion::TextSpan, ptr: *const std::ffi::c_char) {
        self.text = span;
        self.text_ptr = ptr;
    }
}

/// State behind `zhuyin_instance_t *`.
pub(crate) struct CapiInstance<C = Instance<Zhuyin>, S = CapiInstanceState, O = ContextOwner> {
    /// Retains the sole runtime allocation after the public context is finalised.
    pub(crate) owner: O,
    /// The composition half — input, parse-mode state machine,
    /// constraints, re-anchored window — shared with
    /// the pinyin facade.
    pub(crate) core: C,
    pub(crate) state: S,
}

/// ABI presentation state retained independently of phrase storage.
pub(crate) struct CapiInstanceState {
    /// Snapshotted candidates, rebuilt by `zhuyin_guess_candidates_*`:
    /// the rows `lookup_candidate_t *` pointers address and the packed
    /// strings they read.
    pub(crate) candidates: oxpinyin::conversion::CandidateSnapshot<CapiCandidate>,
}

pub(crate) type CapiInstanceRead<'a> =
    CapiInstance<Session<'a, Zhuyin>, &'a CapiInstanceState, &'a ContextOwner>;
pub(crate) type CapiInstanceMut<'a> =
    CapiInstance<Session<'a, Zhuyin>, &'a mut CapiInstanceState, &'a ContextOwner>;

/// Shared ownership of one context allocation, including its sole runtime.
/// Handles retain ownership; every access still borrows only for one C call.
pub(crate) type ContextOwner = Rc<UnsafeCell<CapiContext>>;

/// Borrow the shared allocation exclusively for one C call.
/// # Safety
/// No other call or retained Rust borrow may access this allocation until
/// the returned borrow ends, including through another owning handle.
pub(crate) unsafe fn owner_mut(owner: &mut ContextOwner) -> &mut CapiContext {
    // SAFETY: ownership guarantees liveness; the C caller's one-call-at-a-time
    // contract, not uniqueness of the reference count, guarantees exclusivity.
    unsafe { &mut *owner.get() }
}

/// Retain the backing allocation while the public context handle is live.
/// # Safety
/// `ptr` must be a live context; the caller serializes operations on it.
pub(crate) unsafe fn context_owner(ptr: *mut ZhuyinContext) -> ContextOwner {
    // SAFETY: the public handle is live for this call; clone only its owner.
    Rc::clone(unsafe { handles::context_ref(ptr) })
}

/// Box the context's reference-counted owner as the public C handle.
pub(crate) fn box_context(context: CapiContext) -> *mut ZhuyinContext {
    handles::box_context(Rc::new(UnsafeCell::new(context)))
}

/// Borrow a live public context exclusively for one operation.
/// # Safety
/// `ptr` is live; no call or borrow through any handle overlaps this one.
pub(crate) unsafe fn context_mut<'a>(ptr: *mut ZhuyinContext) -> &'a mut CapiContext {
    // SAFETY: The caller keeps the public handle live and grants exclusive access.
    let owner = unsafe { handles::context_mut(ptr) };
    // SAFETY: No call or borrow through any other handle shares this access.
    unsafe { owner_mut(owner) }
}

/// Borrow the runtime retained by an instance, without its public context.
/// # Safety
/// `ptr` is live; all earlier readers have ended and the C caller grants
/// exclusive access across every handle sharing this runtime for this call.
pub(crate) unsafe fn instance_context_mut<'a>(ptr: *mut ZhuyinInstance) -> &'a mut CapiContext {
    // SAFETY: The instance is live and the caller grants exclusive access to it.
    let instance = unsafe { handles::instance_mut(ptr) };
    // SAFETY: The instance retains the context, and the caller excludes
    // access through any other instance, iterator or the public context.
    unsafe { owner_mut(&mut instance.owner) }
}

/// Borrow the context that a handle retains, exclusively, through the shared owner.
/// # Safety
/// No other call or retained Rust borrow may access this allocation until the returned
/// borrow ends, including through another owning handle.
unsafe fn owner_exclusive<'a>(owner: &ContextOwner) -> &'a mut CapiContext {
    // SAFETY: ownership guarantees liveness; the C caller's one-call-at-a-time
    // contract, not uniqueness of the reference count, guarantees exclusivity.
    unsafe { &mut *owner.get() }
}

/// Borrow this call's instance and its context for one operation that changes no
/// presentation state.
/// # Safety
/// The instance must be live and all calls sharing its runtime serialized. No other
/// view of the instance or its context may overlap the returned one.
pub(crate) unsafe fn instance_ref<'a>(ptr: *mut ZhuyinInstance) -> CapiInstanceRead<'a> {
    // SAFETY: the caller supplies a live instance and serializes all shared-handle calls.
    let instance = unsafe { handles::instance_mut(ptr) };
    // SAFETY: the instance retains the allocation; the C caller excludes every other
    // access to it for this call.
    let context = unsafe { owner_exclusive(&instance.owner) };
    CapiInstance {
        owner: &instance.owner,
        core: context.core.session(&mut instance.core),
        state: &instance.state,
    }
}

/// Borrow this call's instance and its context for one operation.
/// # Safety
/// The instance must be live, with no overlapping access through any shared handle.
pub(crate) unsafe fn instance_mut<'a>(ptr: *mut ZhuyinInstance) -> CapiInstanceMut<'a> {
    // SAFETY: the caller grants exclusive access to this live instance.
    let instance = unsafe { handles::instance_mut(ptr) };
    // SAFETY: the instance retains the allocation; the C caller excludes every other
    // access to it for this call.
    let context = unsafe { owner_exclusive(&instance.owner) };
    CapiInstance {
        owner: &instance.owner,
        core: context.core.session(&mut instance.core),
        state: &mut instance.state,
    }
}

/// Train with exclusive access to the context, after all read views have ended.
/// # Safety
/// The caller supplies a live instance and exclusive access across all shared handles.
pub(crate) unsafe fn train_instance(
    ptr: *mut ZhuyinInstance,
    index: u8,
) -> Result<bool, oxpinyin::conversion::EngineError> {
    // SAFETY: the caller grants this operation exclusive access to the live instance.
    let instance = unsafe { handles::instance_mut(ptr) };
    // SAFETY: the owner retains the allocation; serialized C calls exclude other readers.
    let context = unsafe { owner_mut(&mut instance.owner) };
    context.core.session(&mut instance.core).train(index)
}

mod handles {
    use super::*;

    /// Grants a shared borrow of the boxed owner.
    ///
    /// # Safety
    ///
    /// `ptr` must come from `box_context` and remain live through `'a`.
    /// No mutation of the boxed owner may overlap the borrow.
    pub(crate) unsafe fn context_ref<'a>(ptr: *mut ZhuyinContext) -> &'a ContextOwner {
        // SAFETY: Caller guarantees the pointer is valid for the chosen lifetime.
        unsafe { &*(ptr.cast::<ContextOwner>()) }
    }

    /// Grants exclusive access to the boxed owner.
    ///
    /// # Safety
    ///
    /// `ptr` must come from `box_context` and remain live through `'a`.
    /// No other access to the boxed owner may overlap the borrow.
    pub(crate) unsafe fn context_mut<'a>(ptr: *mut ZhuyinContext) -> &'a mut ContextOwner {
        // SAFETY: Caller guarantees the pointer is valid and unique for the chosen lifetime.
        unsafe { &mut *(ptr.cast::<ContextOwner>()) }
    }

    /// Grants exclusive access to the boxed instance.
    ///
    /// # Safety
    ///
    /// `ptr` must come from `box_instance` and remain live through `'a`.
    /// No other access to the boxed instance may overlap the borrow.
    pub(crate) unsafe fn instance_mut<'a>(ptr: *mut ZhuyinInstance) -> &'a mut CapiInstance {
        // SAFETY: Caller guarantees the pointer is valid and unique for the chosen lifetime.
        unsafe { &mut *(ptr.cast::<CapiInstance>()) }
    }

    /// Converts a backing context into a handle pointer for return to C.
    pub(crate) fn box_context(ctx: ContextOwner) -> *mut ZhuyinContext {
        Box::into_raw(Box::new(ctx)).cast()
    }

    /// Converts a backing instance into a handle pointer for return to C.
    pub(crate) fn box_instance(inst: CapiInstance) -> *mut ZhuyinInstance {
        Box::into_raw(Box::new(inst)).cast()
    }

    /// Casts a lookup-candidate handle pointer back to its backing.
    ///
    /// # Safety
    ///
    /// `ptr` must be non-null and point into an active backing
    /// `candidates` vec (produced by `candidate_ptr`). The candidate must
    /// stay alive, and valid for shared access, for the returned
    /// lifetime `'a`.
    pub(crate) unsafe fn candidate_ref<'a>(ptr: *mut LookupCandidate) -> &'a CapiCandidate {
        // SAFETY: Caller guarantees the pointer is valid for the chosen lifetime.
        unsafe { &*(ptr.cast::<CapiCandidate>()) }
    }

    /// Returns a lookup-candidate handle pointer to a backing candidate.
    pub(crate) const fn candidate_ptr(cand: &CapiCandidate) -> *mut LookupCandidate {
        (cand as *const CapiCandidate as *mut CapiCandidate).cast()
    }
}
pub(crate) use handles::{box_instance, candidate_ptr, candidate_ref};
