//! The contexts `pinyin_init` handed out and `pinyin_fini` has not yet taken
//! back.
//!
//! `pinyin_alloc_instance` on a context that was already finalised reads the
//! freed context at the pin (`context->m_phrase_index`, `pinyin.cpp:1322`):
//! a use after free that happens to survive. A Rust handle cannot read freed
//! memory, and the address says nothing about whether it is still live, so
//! the entry points that a finalised context can reach consult this set
//! instead.

use std::sync::{Mutex, MutexGuard};

use crate::types::PinyinContext;

/// Tracks the addresses issued by one C facade until it finalizes each context.
/// Each facade owns a separate registry.
struct LiveContexts {
    addresses: Mutex<Vec<usize>>,
}

impl LiveContexts {
    /// Creates an empty registry for the facade's static.
    #[must_use]
    const fn new() -> Self {
        Self {
            addresses: Mutex::new(Vec::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<usize>> {
        self.addresses
            .lock()
            .unwrap_or_else(|_| std::process::abort())
    }

    /// Records an address once, even if it was already registered.
    fn register(&self, address: usize) {
        let mut live = self.lock();
        if !live.contains(&address) {
            live.push(address);
        }
    }

    /// Removes an address and reports whether it was present, under one lock.
    fn unregister(&self, address: usize) -> bool {
        let mut live = self.lock();
        let before = live.len();
        live.retain(|held| *held != address);
        if live.is_empty() {
            // The static outlives all contexts. Release the last allocation here.
            *live = Vec::new();
        }
        live.len() != before
    }

    /// Reports whether a registered context is still live.
    #[must_use]
    fn contains(&self, address: usize) -> bool {
        self.lock().contains(&address)
    }
}

static LIVE: LiveContexts = LiveContexts::new();

/// Records a context `pinyin_init` just boxed.
pub(crate) fn register(context: *mut PinyinContext) {
    LIVE.register(context.addr());
}

/// Forgets a context `pinyin_fini` is about to free. Answers whether the
/// registry held it: the test and the removal are one step under the lock,
/// so of two calls on one context exactly one sees `true`.
pub(crate) fn unregister(context: *mut PinyinContext) -> bool {
    LIVE.unregister(context.addr())
}

/// Whether `context` was handed out and not finalised since.
pub(crate) fn is_live(context: *mut PinyinContext) -> bool {
    LIVE.contains(context.addr())
}

#[cfg(test)]
mod tests;
