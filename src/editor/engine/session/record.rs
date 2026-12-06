//! The selection record: the composition offset and chosen token history.
//!
//! The offset anchors lookup and the history feeds training. Once forcings
//! exist, the constraint store is their source of truth.

use crate::dictionary::vocab::PhraseToken;

/// The user's selections in this composition.
#[derive(Clone, Debug, Default)]
pub(super) struct SelectionRecord {
    /// Bytes of raw input consumed by selections. Never past its length.
    consumed: usize,
    /// The pinned phrase tokens in selection order.
    history: Vec<PhraseToken>,
}

impl SelectionRecord {
    /// Bytes consumed by selections — the composition offset.
    pub(super) const fn consumed(&self) -> usize {
        self.consumed
    }

    /// The pinned tokens in selection order.
    pub(super) fn history(&self) -> &[PhraseToken] {
        &self.history
    }

    /// Empties the record. The caller clears the constraint store alongside it.
    pub(super) fn clear(&mut self) {
        self.consumed = 0;
        self.history.clear();
    }

    /// Replaces the history with a chosen n-best row's whole token path.
    pub(super) fn replace_history(&mut self, tokens: impl Iterator<Item = PhraseToken>) {
        self.history.clear();
        self.history.extend(tokens);
    }

    /// Advances the composition offset, including a fallback n-best row
    /// that matched no stored row. The offset stops at the end of the
    /// `raw_len` bytes of input: an n-best row from results that a shorter
    /// parse kept (`pinyin.cpp:1497-1525` leaves them) can span past it.
    pub(super) fn set_consumed(&mut self, consumed: usize, raw_len: usize) {
        self.consumed = consumed.min(raw_len);
    }

    /// Rebuilds the offset and history from the surviving forcings, in
    /// matrix order. Free gaps contribute no token to the history.
    pub(super) fn rebuild_from_constraints(
        &mut self,
        raw_len: usize,
        runs: &[(usize, usize, PhraseToken)],
    ) {
        self.consumed = runs.last().map_or(0, |(_, end, _)| *end).min(raw_len);
        self.replace_history(runs.iter().map(|(_, _, token)| *token));
    }
}
