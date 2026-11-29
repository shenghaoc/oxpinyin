//! The candidate lookup of one guess: where the lookup reads its window, and the
//! window itself.

use crate::editor::engine::{CandidateList, EngineError};
use crate::editor::instance::{InstanceState, InstanceView};
use crate::editor::offsets::{
    double_offset_is_mid_key, double_session_offset, zhuyin_lookup_session_offset,
    zhuyin_offset_is_mid_key, zhuyin_original_offset, zhuyin_session_offset,
};

/// The candidate window of one guess, with the place the lookup read it.
#[derive(Debug)]
pub(crate) struct CandidateLookup {
    /// The matrix column the lookup searched, in the session's coordinates.
    pub session_offset: usize,
    /// The lookup is strictly inside a key: only the prepended sentence rows are kept.
    pub sentence_rows_only: bool,
    /// The engine's window at [`Self::session_offset`].
    pub window: CandidateList,
}

impl<
    S: std::borrow::Borrow<InstanceState>,
    E: std::borrow::Borrow<crate::editor::engine::SessionState>,
> InstanceView<'_, S, E>
{
    /// Whether the session holds a composition.
    #[must_use]
    pub(crate) fn is_composing(&self) -> bool {
        self.session.is_composing()
    }

    /// Whether the last guess sorted without the sentence candidate
    /// (`SORT_WITHOUT_SENTENCE_CANDIDATE`, `pinyin.h:56`).
    #[must_use]
    pub(crate) fn sorts_without_sentence_candidate(&self) -> bool {
        self.session.sort_options() & crate::editor::engine::SORT_WITHOUT_SENTENCE_CANDIDATE != 0
    }

    /// Whether the facade's `guint32` unigram total is zero: the loaded
    /// libraries' sum, the user store's deltas and the accepted
    /// `token_add_unigram_frequency` deltas, wrapped.
    pub(crate) fn total_is_zero(&self) -> bool {
        self.lm.amplified_total() == 0
    }

    /// Whether the libzhuyin parse matrix holds a key.
    #[must_use]
    pub(crate) fn zhuyin_matrix_has_keys(&self) -> bool {
        if self.parsed_len == 0 {
            return false;
        }
        if let Some(parse) = self.zhuyin_parse() {
            return !parse.keys().is_empty();
        }
        if let Some(parse) = self.double_parse() {
            return !parse.keys().is_empty();
        }
        if let Some(parse) = self.full_parse() {
            return !parse.keys().is_empty();
        }
        // Hanyu's only consumed bytes without keys are apostrophes
        // (074a2219, storage/pinyin_parser2.cpp:238-250,360-378).
        // Inspect the consumed prefix without rebuilding the parse matrix.
        self.session
            .raw_input()
            .iter()
            .take(self.parsed_len)
            .any(|byte| *byte != b'\'')
    }

    /// The original zhuyin offset of the session offset `offset`, or `None` when the
    /// active parse is not a zhuyin keyboard parse.
    #[must_use]
    pub(crate) fn zhuyin_original_offset(&self, offset: usize) -> Option<usize> {
        self.zhuyin_parse()
            .map(|parse| zhuyin_original_offset(parse, offset))
    }
}

impl<
    S: std::borrow::BorrowMut<InstanceState>,
    E: std::borrow::BorrowMut<crate::editor::engine::SessionState>,
> InstanceView<'_, S, E>
{
    /// Starts a libpinyin candidate guess: stores `sort_option` when the parse matrix
    /// holds a key. Returns whether the guess can look up, which needs a key and a
    /// composition.
    pub(crate) fn begin_pinyin_candidate_guess(&mut self, sort_option: u32) -> bool {
        if !self.mode_has_keys() {
            return false;
        }
        self.session.set_sort_options(sort_option);
        self.session.is_composing()
    }

    /// The libpinyin candidate lookup at `normalized`, the caller's offset after
    /// `Self::candidate_lookup_column`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the engine's lookup.
    pub(crate) fn lookup_pinyin_candidates(
        &mut self,
        normalized: usize,
    ) -> Result<CandidateLookup, EngineError> {
        // Search on every guess, including the composition offset: library
        // visibility can change without a parse (074a2219 pinyin.cpp:2193,
        // :2224-2262).
        //
        // The caller's offset lives in the active parse mode's ORIGINAL input
        // coordinates — the pin's matrix keeps each key at its key rest's
        // `m_raw_begin` (`phonetic_key_matrix.cpp:52-56`) for every scheme —
        // while the double-pinyin and chewing sessions are driven with the
        // `'`-joined full-pinyin spelling. Those seams map the offset across to
        // the matrix column of the key it starts (`*_session_offset`: 0, or the
        // apostrophe in front of the key, the column a forcing there spells
        // under); plain and index-parsed full pinyin are the identity.
        let session_offset = if let Some(parse) = self.double_parse() {
            double_session_offset(parse, normalized)
        } else if let Some(parse) = self.zhuyin_parse() {
            zhuyin_session_offset(parse, normalized)
        } else {
            normalized
        };
        // A lookup strictly inside a key of the active transformed parse: the
        // pin's matrix column there is empty (keys sit on their key rests'
        // `m_raw_begin` only), so the search finds nothing and the list is the
        // prepended sentence rows alone (`pinyin.cpp:2224-2262`, `:2295-2296`).
        // The rows keep their spans at the containing key for a later choose,
        // as in the zhuyin facade (issue #577); only its sentence rows are
        // snapshot.
        let sentence_rows_only = if let Some(parse) = self.double_parse() {
            double_offset_is_mid_key(parse, normalized)
        } else if let Some(parse) = self.zhuyin_parse() {
            zhuyin_offset_is_mid_key(parse, normalized)
        } else {
            false
        };
        // The facade total is zero and the lookup searches: ranking a searched
        // row aborts.
        let abort_on_rank = !sentence_rows_only && self.total_is_zero();
        let window = self
            .session
            .candidates_at_for_abi(session_offset, abort_on_rank)?;
        Ok(CandidateLookup {
            session_offset,
            sentence_rows_only,
            window,
        })
    }

    /// The libzhuyin candidate lookup at `normalized`, the caller's offset after
    /// `Self::candidate_lookup_column`, after the cursor or before it.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the engine's lookup.
    pub(crate) fn lookup_zhuyin_candidates(
        &mut self,
        normalized: usize,
        before_cursor: bool,
    ) -> Result<CandidateLookup, EngineError> {
        // The before-cursor entry searches the spans ENDING at the offset
        // (the engine's backward-anchored window builder, the pin's
        // `search_matrix` walk over `(start, offset)`); the after-cursor
        // entry searches the span STARTING at it. Offsets cross the seam in
        // the session's `'`-joined raw-buffer coordinates: the original
        // zhuyin offset maps through `zhuyin_lookup_session_offset`, whose
        // terminal case answers the buffer's one-past-end (the pin's
        // reserved slot). Every after-cursor guess searches again, even at
        // the composition offset: unload may have changed library visibility
        // without a parse (074a2219 zhuyin.cpp:1468-1512).
        let session_offset = if let Some(parse) = self.zhuyin_parse() {
            zhuyin_lookup_session_offset(
                parse,
                self.session.raw_input().len(),
                normalized,
                before_cursor,
            )
        } else {
            normalized
        };
        // An after-cursor lookup strictly inside a key: the pin's matrix column
        // there is empty (keys sit on their key rests' `m_raw_begin` only), so
        // every `search_matrix` answers nothing and the list is the prepended
        // sentence rows alone (`zhuyin.cpp:1498-1512`, `:1624-1626`). The
        // mapped column is the containing key's, which would answer that key's
        // window instead (issue #577); keep the window anchored there for a
        // later choose, but snapshot only its sentence rows.
        let sentence_rows_only = !before_cursor
            && self
                .zhuyin_parse()
                .is_some_and(|parse| zhuyin_offset_is_mid_key(parse, normalized));
        // The before-cursor window is re-anchored just like the after-cursor
        // one: the C facade's snapshot records each row's index into THIS list,
        // so a later `zhuyin_choose_candidate` must resolve it here and not
        // against an after-cursor window — the two differ in general, and the
        // caller would commit a row it never displayed. The anchor is the
        // buffer start rather than the lookup offset because the ending-at
        // window is END-anchored; see `BEFORE_CURSOR_ANCHOR`.
        let searched_here = !sentence_rows_only
            && (!before_cursor
                || self.zhuyin_parse().is_none_or(|parse| {
                    zhuyin_original_offset(parse, session_offset) == normalized
                }));
        let abort_on_rank = searched_here && self.total_is_zero();
        let window = if before_cursor {
            self.session
                .candidates_ending_at_for_abi(session_offset, abort_on_rank)?
        } else {
            self.session
                .candidates_at_for_abi(session_offset, abort_on_rank)?
        };
        Ok(CandidateLookup {
            session_offset,
            sentence_rows_only,
            window,
        })
    }
}
