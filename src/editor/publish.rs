//! The fill of an instance's candidate list: the rows of one guess, each with its own
//! span, its token and its text.

use crate::conversion::candidate::{Candidate, CandidateKind, CandidateList};
use crate::dictionary::vocab::PhraseText;
use crate::editor::candidates::{CandidateKey, Candidates};
use crate::editor::engine::{BEFORE_CURSOR_ANCHOR, EngineError};
use crate::editor::flavor::{Pinyin, PinyinCandidateKind, Zhuyin, ZhuyinCandidateKind};
use crate::editor::instance::{InstanceState, InstanceView, published_bound};
use crate::editor::predict::{PredictError, PredictedSource};
use crate::input::Column;
use crate::marshal::{phrase_text_bytes, phrase_text_len};

/// The key of a row with no token, no span and no rank.
const NO_KEY: CandidateKey = CandidateKey {
    token: None,
    begin: Column::new(0),
    end: Column::new(0),
    nbest_index: 0,
};

impl<
    S: std::borrow::BorrowMut<InstanceState>,
    E: std::borrow::BorrowMut<crate::editor::engine::SessionState>,
> InstanceView<'_, S, E>
{
    /// Runs the libpinyin candidate lookup at `normalized`, the caller's `offset` after
    /// `Self::candidate_lookup_column`, and adds its rows to `out`. Each row has its span in
    /// the caller's original coordinates.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the engine's lookup. No row is added.
    pub(crate) fn publish_pinyin_candidates(
        &mut self,
        offset: usize,
        normalized: usize,
        out: &mut Candidates<Pinyin>,
    ) -> Result<(), EngineError> {
        let lookup = self.lookup_pinyin_candidates(normalized)?;
        let window = &lookup.window;
        // One reservation for the rows and one for the texts. The size is the texts'
        // encoded length, so the loop encodes each text once.
        out.reserve(
            window.len(),
            window
                .iter()
                .map(|cand| phrase_text_len(cand.text()) + 1)
                .sum(),
        );
        let images = self.abi_key_images();
        let rows = PinyinRows {
            offset,
            session_offset: lookup.session_offset,
            sentence_rows_only: lookup.sentence_rows_only,
            images: images.as_deref(),
        };
        let first = out.len();
        for cand in window {
            if let Some((kind, key)) = rows.row(cand) {
                push_row(out, cand.text(), kind, key);
            }
        }
        // The sole row whose phrase item cannot be read. The pin ignores the failed read
        // and keeps the row's NULL string (`pinyin.cpp:110`, `:1627-1645`, `:1995-2039`
        // at 074a2219); with one row, the duplicate removal compares no strings
        // (`:2059-2075`).
        if out.len() == first {
            push_sole_unreadable(out, window, move |cand| rows.row(cand));
        }
        // Every row now has its span. The window's storage goes back to the session
        // for the next guess.
        self.publish_window(lookup.window);
        Ok(())
    }

    /// Runs the libzhuyin candidate lookup at `normalized`, the caller's offset after
    /// `Self::candidate_lookup_column`, and adds its rows to `out`: the spans that end at
    /// the offset before the cursor, the spans that start at it after the cursor.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the engine's lookup. No row is added.
    pub(crate) fn publish_zhuyin_candidates(
        &mut self,
        normalized: usize,
        before_cursor: bool,
        out: &mut Candidates<Zhuyin>,
    ) -> Result<(), EngineError> {
        let lookup = self.lookup_zhuyin_candidates(normalized, before_cursor)?;
        let window = &lookup.window;
        // The session-coordinate origin that the window's rows are measured from, so
        // that a row's absolute span start is `anchor + span_start()`.
        let anchor = if before_cursor {
            BEFORE_CURSOR_ANCHOR
        } else {
            lookup.session_offset
        };
        let normal = if before_cursor {
            ZhuyinCandidateKind::NormalBeforeCursor
        } else {
            ZhuyinCandidateKind::NormalAfterCursor
        };
        out.reserve(
            window.len(),
            window
                .iter()
                .map(|cand| phrase_text_len(cand.text()) + 1)
                .sum(),
        );
        // A row's offsets are in the session's `'`-joined coordinates under a zhuyin
        // keyboard parse. The caller's are in the original input's.
        let rows = ZhuyinRows {
            normalized,
            before_cursor,
            sentence_rows_only: lookup.sentence_rows_only,
            anchor,
            normal,
            parse: self.zhuyin_parse(),
        };
        // The rows keep the window's order, so a BEST_MATCH row stays at the head.
        let first = out.len();
        for cand in window {
            if let Some((kind, key)) = rows.row(cand) {
                push_row(out, cand.text(), kind, key);
            }
        }
        // The sole row whose phrase item cannot be read. The pin ignores the failed read
        // and keeps the row's NULL string (`zhuyin.cpp:90`, `:1096-1105`, `:1335-1338` at
        // 074a2219); with one row, the duplicate removal compares no strings
        // (`:1365-1390`).
        if out.len() == first {
            push_sole_unreadable(out, window, move |cand| rows.row(cand));
        }
        self.publish_window(lookup.window);
        Ok(())
    }

    /// Runs `pinyin_guess_predicted_candidates` (`pinyin.cpp:2411-2451`) after the caller
    /// emptied `out`: stores the prefix tokens, then adds each predicted row in its final
    /// order. `lambda` is the `table.conf` value. The rows have the pin's default span,
    /// `m_begin = m_end = 0` (`pinyin.cpp:114`).
    ///
    /// # Errors
    ///
    /// Returns [`PredictError`] when the gram walk refuses. No row is added.
    pub(crate) fn publish_predicted(
        &mut self,
        prefix: Option<&PhraseText>,
        lambda: f32,
        out: &mut Candidates<Pinyin>,
    ) -> Result<bool, PredictError> {
        self.guess_predicted(prefix, lambda, |row| {
            let kind = match row.source {
                PredictedSource::Bigram => PinyinCandidateKind::PredictedBigram,
                PredictedSource::Prefix => PinyinCandidateKind::PredictedPrefix,
            };
            let key = CandidateKey {
                token: Some(row.token),
                ..NO_KEY
            };
            match row.text {
                Some(text) => push_row(out, text, kind, key),
                None => out.push_textless(kind, key),
            }
        })
    }
}

impl<
    S: std::borrow::Borrow<InstanceState>,
    E: std::borrow::Borrow<crate::editor::engine::SessionState>,
> InstanceView<'_, S, E>
{
    /// Prepends the punctuations of each prediction prefix token to `out`, in prefix
    /// order then table order, keeping the first of equal strings
    /// (`pinyin.cpp:2468-2494` at 074a2219). The pin's `g_strv_contains` compares C
    /// strings with `g_str_equal`; `phrase_text_bytes` is that string, so equal bytes
    /// are the test. The rows already in `out` take no part, and the pin's reverse
    /// `g_array_prepend_val` leaves the punctuations first in this order.
    pub(crate) fn publish_punctuations(&self, out: &mut Candidates<Pinyin>) {
        let first = out.len();
        for token in self.session.candidate_prefixes() {
            for punct in self.dict.punctuations(*token) {
                let bytes = phrase_text_bytes(&punct);
                if out[first..].iter().any(|row| {
                    row.text_c_str()
                        .is_some_and(|text| text.to_bytes() == &*bytes)
                }) {
                    continue;
                }
                out.push(&bytes, PinyinCandidateKind::PredictedPunctuation, NO_KEY);
            }
        }
        out.move_last_to_front(out.len() - first);
    }
}

/// What the pinyin row of a candidate depends on besides the candidate. The publish loop
/// and the sole-row pass each take a copy, so the loop keeps these values in registers.
#[derive(Clone, Copy)]
struct PinyinRows<'a> {
    /// The caller's guess offset.
    offset: usize,
    /// The session offset of the lookup.
    session_offset: usize,
    /// Whether the lookup lists the sentence and LONGER rows only.
    sentence_rows_only: bool,
    /// The original spans of the keys, when the input has a transform.
    images: Option<&'a [crate::editor::instance::KeyImage]>,
}

impl PinyinRows<'_> {
    /// The original-coordinate bound of a session position, the inverse of the mapping
    /// that a choose applies: a key's column maps to its original start, a key's text end
    /// to its original end, and a position inside a key, such as a divided or resplit
    /// column (`phonetic_key_matrix.cpp:150-200`), to the same distance into the key's
    /// original span.
    #[inline(always)]
    fn bound(self, position: usize) -> usize {
        self.images
            .map_or(position, |images| published_bound(images, position))
    }

    /// The type and key of the row that the pin lists for `cand`, or `None` when it lists
    /// none.
    #[inline(always)]
    fn row(self, cand: &Candidate) -> Option<(PinyinCandidateKind, CandidateKey)> {
        // The engine's remaining-raw-input `Fallback` row keeps `select` meaningful
        // when no phrase is found. The pin has no raw-input fallback: an empty
        // matrix answers false (`pinyin.cpp:2193`), an empty result answers true
        // with no rows.
        if cand.kind() == CandidateKind::Fallback {
            return None;
        }
        // A LONGER row is the engine's token-carrying row with the zero span that
        // the pin's prepend leaves (`m_begin == m_end == 0`, never set for the
        // type). A normal phrase row always covers at least one key, so a token and
        // zero consumed bytes name the type. The raw span decides the type under a
        // transform (double pinyin, the zhuyin keyboards) too.
        let is_longer = cand.token().is_some() && cand.consumed_bytes() == 0;
        // A lookup strictly inside a key: the pin's column there is empty, so the
        // span loop finds no phrase row, but its two prepends still run
        // (`pinyin.cpp:2292-2296`). The list is the sentence rows with the LONGER
        // row beneath them.
        if self.sentence_rows_only && cand.kind() != CandidateKind::Sentence && !is_longer {
            return None;
        }
        let kind = match cand.kind() {
            CandidateKind::Sentence => PinyinCandidateKind::NbestMatch,
            CandidateKind::Addon => PinyinCandidateKind::Addon,
            CandidateKind::Phrase | CandidateKind::Fallback if is_longer => {
                PinyinCandidateKind::Longer
            }
            CandidateKind::Phrase | CandidateKind::Fallback => PinyinCandidateKind::Normal,
        };
        // The pin's `m_begin` and `m_end`: `m_begin` is the caller's guess offset
        // itself (`start = offset`, `pinyin.cpp:2228`, `:2246`), and `m_end` the
        // span end in the same coordinates (`:103-104`). A sentence or LONGER row
        // keeps the default zero span (`:114`; `_prepend_sentence_candidates`,
        // `:1936-1950`).
        let (begin, end) = if is_longer || cand.kind() == CandidateKind::Sentence {
            (0, 0)
        } else {
            (
                self.offset,
                self.bound(cand.span_end_at(self.session_offset)),
            )
        };
        Some((
            kind,
            CandidateKey {
                token: cand.token(),
                begin: Column::new(begin),
                end: Column::new(end),
                nbest_index: cand.nbest_index(),
            },
        ))
    }
}

/// What the zhuyin row of a candidate depends on besides the candidate. The publish loop
/// and the sole-row pass each take a copy, so the loop keeps these values in registers.
#[derive(Clone, Copy)]
struct ZhuyinRows<'a> {
    /// The caller's offset after `candidate_lookup_column`.
    normalized: usize,
    /// Whether the window holds the spans that end at the offset.
    before_cursor: bool,
    /// Whether the lookup lists the sentence rows only.
    sentence_rows_only: bool,
    /// The session-coordinate origin that the window's rows are measured from, so that
    /// a row's absolute span start is `anchor + span_start()`.
    anchor: usize,
    /// The type of a phrase row.
    normal: ZhuyinCandidateKind,
    /// The zhuyin keyboard parse, when the input has one.
    parse: Option<&'a crate::input::parser::ZhuyinParse>,
}

impl ZhuyinRows<'_> {
    /// The original offset of the session offset `position`.
    #[inline(always)]
    fn original_end(self, position: usize) -> usize {
        self.parse.map_or(position, |parse| {
            crate::editor::offsets::zhuyin_original_offset(parse, position)
        })
    }

    /// The type and key of the row that the pin lists for `cand`, or `None` when it lists
    /// none.
    #[inline(always)]
    fn row(self, cand: &Candidate) -> Option<(ZhuyinCandidateKind, CandidateKey)> {
        if cand.kind() == CandidateKind::Fallback {
            return None;
        }
        // The after-cursor window at an offset inside a key, where the pin's matrix
        // column is empty (issue #577): the sentence rows and nothing else.
        if self.sentence_rows_only && cand.kind() != CandidateKind::Sentence {
            return None;
        }
        // Before-cursor law: only candidates whose span ends at the requested
        // original offset. At offset 0 no span ends there, so the before-cursor
        // window is empty, as the pin's `guess_candidates_before_cursor` is. The
        // sentence rows are exempt: upstream prepends them whatever the offset
        // (`_prepend_sentence_candidates`, `zhuyin.cpp:1624-1626`), and a
        // sentence's consumed span is the whole composition, not a lookup span.
        if self.before_cursor
            && cand.kind() != CandidateKind::Sentence
            && self.original_end(cand.consumed_bytes()) != self.normalized
        {
            return None;
        }
        let begin_session = self.anchor.saturating_add(cand.span_start());
        let begin = if self.parse.is_some() {
            begin_session
                .checked_sub(1)
                .map_or(0, |position| self.original_end(position))
        } else {
            begin_session
        };
        let end = self.original_end(self.anchor.saturating_add(cand.consumed_bytes()));
        Some((
            match cand.kind() {
                CandidateKind::Sentence => ZhuyinCandidateKind::BestMatch,
                CandidateKind::Phrase | CandidateKind::Addon | CandidateKind::Fallback => {
                    self.normal
                }
            },
            CandidateKey {
                token: cand.token(),
                begin: Column::new(begin),
                end: Column::new(end),
                nbest_index: 0,
            },
        ))
    }
}

/// Adds the window's sole unreadable row with no text. The caller calls this only when
/// it listed no row of the window. `row` gives the type and key of the row that the pin
/// lists for a candidate. This pass is out of line and cold, so the per-row publish code
/// stays as it is without the sole row.
#[cold]
#[inline(never)]
fn push_sole_unreadable<F: crate::editor::flavor::Flavor>(
    out: &mut Candidates<F>,
    window: &CandidateList,
    row: impl Fn(&Candidate) -> Option<(F::CandidateKind, CandidateKey)>,
) {
    if let Some(cand) = window.sole_unreadable_candidate()
        && let Some((kind, key)) = row(&cand)
    {
        out.push_textless(kind, key);
    }
}

/// Adds one row with the bytes of `text`. A row whose bytes the list refuses is left out.
fn push_row<F: crate::editor::flavor::Flavor>(
    out: &mut Candidates<F>,
    text: &PhraseText,
    kind: F::CandidateKind,
    key: CandidateKey,
) {
    out.push(&phrase_text_bytes(text), kind, key);
}
