//! The cursor/offset navigation laws over the active parse mode's own
//! coordinates.
//!
//! The cursor → lookup-offset normalization and the word-level left/right
//! moves port the pin's matrix laws over the engine's positional data —
//! `crate::editor::engine::lookup_offset_over_spans` and the `*_word_offset`
//! pair. Where the pin's `_check_offset` aborts, these answer an error
//! for the C layers to act on.
//!
//! Parse-mode dispatch mirrors [`InstanceView::validate_lookup_offset`]:
//! plain full pinyin runs the law over the session's own buffer; LUOMA /
//! `SECONDARY_ZHUYIN` run it over the stored original input with the
//! index parse's key spans (the pinned index parse consumes `'` as the
//! same separator); double pinyin and the zhuyin keyboards hold no
//! zero-key columns, so the law steps their parse's key spans only.

use crate::editor::engine::Law;
use crate::editor::engine::{KeySpans, MatrixKey};

use crate::editor::instance::{InstanceState, InstanceView, ModeParse};

/// One original-coordinate ABI column's first item: the packed key and its
/// raw begin and end. A packed `0` is a zero key (or a key with no
/// `PhoneticKey` spelling, which the pin's tests treat alike).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct AbiItem {
    /// The packed `PhoneticKey`.
    pub(crate) packed: u16,
    /// The raw begin (`m_raw_begin`).
    pub(crate) begin: usize,
    /// The raw end (`m_raw_end`).
    pub(crate) end: usize,
}

/// One key of the key matrix, with the bytes of the input that it covers.
///
/// [`Session::column_keys`](crate::editor::Session::column_keys) answers every key of a
/// column. [`Session::key_at`](crate::editor::Session::key_at) answers the first key of
/// one, with two differences: it answers `None` at the reserved column, where
/// `column_keys` lists the zero key, and under the libpinyin law it skips a column whose
/// only key is a separator's zero key and answers from the next column. A zero key,
/// [`PhoneticKey::default()`](crate::input::PhoneticKey), has no spelling: it stands for a
/// consumed `'` separator or for the reserved column after the parsed input, and covers
/// one byte.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KeySpan {
    /// The key.
    pub key: crate::input::PhoneticKey,
    /// The position of the first byte of the key (`m_raw_begin`).
    pub begin: crate::input::InputPos,
    /// The position after the last byte of the key (`m_raw_end`).
    pub end: crate::input::InputPos,
}

/// The active parse mode's span source: the coordinate input bytes, its
/// parsed length, the key spans `(start, end)`, and whether `'` is a
/// zero-key separator in that mode.
///
/// `None` for plain full pinyin, whose
/// law runs over the session's own buffer.
pub(crate) struct SpanSource<'a> {
    /// The mode's own input buffer.
    pub input: &'a [u8],
    /// The parse's consumed byte count.
    pub parsed: usize,
    /// The parse's keys, read in place in input order; their
    /// `KeySpans` are the original-coordinate spans.
    pub spans: ModeKeys<'a>,
    /// Whether `'` is a zero-key separator column in this mode.
    pub separators: bool,
}

/// The active parse mode's keys, borrowed from the parse that holds them
/// and read by index, in input order (ordered by begin, the pin's column
/// order). Every getter reads them in place, so a getter costs a binary
/// search instead of a copy of the key list.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ModeKeys<'a> {
    /// The parse-time matrix a scheme parse keeps (`parse_matrix`).
    Matrix(&'a [MatrixKey]),
    /// The matrix the plain full-pinyin session's last parse filled.
    Session(crate::editor::engine::MatrixKeys<'a>),
}

impl ModeKeys<'_> {
    /// The number of keys.
    #[must_use]
    pub(crate) const fn len(&self) -> usize {
        match self {
            Self::Matrix(keys) => keys.len(),
            Self::Session(keys) => keys.len(),
        }
    }

    /// Whether the parse holds no key.
    #[must_use]
    pub(crate) const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns the key at `index` in the active parse mode.
    ///
    /// # Panics
    ///
    /// Panics when `index` is at least [`Self::len`].
    #[must_use]
    pub(crate) fn get(&self, index: usize) -> KeyAt {
        match self {
            Self::Matrix(keys) => matrix_key_at(keys[index]),
            Self::Session(keys) => matrix_key_at(keys.get(index)),
        }
    }

    /// Every key, in input order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = KeyAt> + '_ {
        (0..self.len()).map(|index| self.get(index))
    }
}

impl KeySpans for ModeKeys<'_> {
    fn span_count(&self) -> usize {
        self.len()
    }

    fn span(&self, index: usize) -> (usize, usize) {
        // The binary searches read spans only; skip the spelling lookup.
        match self {
            Self::Matrix(keys) => (keys[index].syllable_start(), keys[index].end()),
            Self::Session(keys) => keys.span(index),
        }
    }
}

/// The ABI's original-coordinate column table, read column by column over
/// the mode's ordered keys rather than built: a real first item, a zero
/// key, or empty. Columns run from 0 to the parsed length inclusive.
struct AbiColumns<'a> {
    keys: ModeKeys<'a>,
    input: &'a [u8],
    separators: bool,
    parsed_len: usize,
}

impl AbiColumns<'_> {
    /// The table's length: the parsed length plus the reserved slot.
    const fn len(&self) -> usize {
        self.parsed_len + 1
    }

    /// The column at `position`; `None` for an empty column or one past
    /// the table.
    fn get(&self, position: usize) -> Option<AbiItem> {
        if position > self.parsed_len {
            return None;
        }
        // The first key placed at its begin owns the column.
        let index = self.keys.first_at_or_after(position);
        if index < self.keys.len() {
            let key = self.keys.get(index);
            if key.begin == position {
                // The Full index variant has only canonical text: its key
                // converts by spelling, as before.
                let packed = key.chewing.to_packed();
                return Some(AbiItem {
                    packed,
                    begin: key.begin,
                    end: key.end,
                });
            }
        }
        if self.keys.is_empty() {
            return None;
        }
        // Zero columns fill from the parsed length on, and at separators
        // at or after the first key when `'` is a separator.
        let zero = position == self.parsed_len
            || (self.separators
                && self.input.get(position) == Some(&b'\'')
                && position >= self.keys.span(0).0);
        zero.then_some(AbiItem {
            packed: 0,
            begin: position,
            end: position + 1,
        })
    }

    /// Whether the column at `position` exists and its first item packs
    /// to `0` — the pin's zero-column test.
    fn packs_zero(&self, position: usize) -> bool {
        self.get(position).is_some_and(|item| item.packed == 0)
    }
}

/// One matrix key at an offset: its parser key, its canonical pinyin
/// spelling, its tone and its raw span.
#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyAt {
    /// The exact parser key.
    pub chewing: crate::input::parser::PhoneticKey,
    /// The key's canonical full-pinyin spelling.
    pub text: &'static str,
    /// The tone consumed with the key, `0` when toneless.
    pub tone: u8,
    /// Inclusive byte offset of the key's first byte.
    pub begin: usize,
    /// Exclusive byte offset one past the key's last byte.
    pub end: usize,
}

impl<
    S: std::borrow::Borrow<InstanceState>,
    E: std::borrow::Borrow<crate::editor::engine::SessionState>,
> InstanceView<'_, S, E>
{
    /// The mode dispatch shared by the three offset laws: zhuyin, then
    /// double pinyin, then the LUOMA / `SECONDARY_ZHUYIN` full-pinyin
    /// index — the same precedence as
    /// [`InstanceView::validate_lookup_offset`], and the union of the two
    /// facades' chains (a facade that never populates a parse state never
    /// takes its branch). Zhuyin and double pinyin hold no zero-key
    /// columns (`separators` false); the index parse consumes `'` as a
    /// separator (`separators` true). Plain full pinyin answers `None`.
    #[must_use]
    pub(crate) fn span_source(&self) -> Option<SpanSource<'_>> {
        self.mode_parse.as_ref().map(|parse| SpanSource {
            input: self.parse_input.as_bytes(),
            parsed: parse.consumed(),
            spans: ModeKeys::Matrix(&self.parse_matrix),
            separators: matches!(parse, ModeParse::Full(_)),
        })
    }

    /// The cursor → lookup-offset law in the instance's active parse
    /// mode.
    ///
    /// Plain full pinyin walks the session's own scan matrix; the
    /// index-parsed schemes walk the index parse's key spans over the
    /// stored original input; double pinyin and zhuyin hold no zero-key
    /// columns and step the parse's key spans in original coordinates.
    ///
    /// # Errors
    ///
    /// Forwards [`EngineError`] where the pin aborts.
    pub(crate) fn lookup_offset(&self, cursor: usize) -> usize {
        match self.span_source() {
            Some(source) => crate::editor::engine::lookup_offset_over_spans(
                source.input,
                source.parsed,
                &source.spans,
                source.separators,
                cursor,
            ),
            None => self.session.lookup_offset_for_cursor(cursor),
        }
    }

    fn left_offset_impl(&self, offset: usize) -> usize {
        match self.span_source() {
            Some(source) => crate::editor::engine::left_word_offset_over_spans(
                source.input,
                source.parsed,
                &source.spans,
                source.separators,
                offset,
            ),
            None => self.session.left_word_offset(offset),
        }
    }

    /// The word-level right-move law in the instance's active parse mode.
    /// `Ok(None)` is the pin's one graceful false: no key starts at the
    /// (zero-run-skipped) position.
    ///
    /// # Errors
    ///
    /// Forwards [`EngineError`] where the pin aborts.
    pub(crate) fn right_offset(&self, offset: usize) -> Option<usize> {
        match self.span_source() {
            Some(source) => crate::editor::engine::right_word_offset_over_spans(
                source.input,
                source.parsed,
                &source.spans,
                source.separators,
                offset,
            ),
            None => self.session.right_word_offset(offset),
        }
    }

    /// The active parse mode's input buffer and whether `'` is a zero-key
    /// separator in that mode — the same dispatch [`Self::span_source`]
    /// and [`InstanceView::validate_lookup_offset`] make. It reads no
    /// matrix, so a caller holding the key list from an earlier
    /// [`Self::mode_key_list`] can take the buffer again after mutating
    /// the session.
    #[must_use]
    pub(crate) fn mode_input(&self) -> (&[u8], bool) {
        match &self.mode_parse {
            Some(parse) => (
                self.parse_input.as_bytes(),
                matches!(parse, ModeParse::Full(_)),
            ),
            None => (self.session.raw_input(), true),
        }
    }

    /// The active parse mode's keys, copied out of
    /// [`Self::mode_key_source`].
    #[must_use]
    pub(crate) fn mode_key_list(&self) -> Vec<KeyAt> {
        self.mode_key_source().iter().collect()
    }

    /// Whether the active parse placed a key in a non-empty input — the
    /// pin's non-empty matrix (`fill_matrix`, `phonetic_key_matrix.cpp:34-38`),
    /// answered without copying the keys.
    #[must_use]
    pub(crate) fn mode_has_keys(&self) -> bool {
        let keys = self.mode_key_source();
        !(self.mode_input().0.is_empty() || keys.is_empty())
    }

    /// The bytes the active parse consumed: the pin's `m_parsed_len`
    /// (`pinyin.cpp:1511`, `zhuyin.cpp:1034`), which every parse stores and
    /// `pinyin_reset` zeroes. Apostrophes count, keys or not, so `'''`
    /// consumes 3 with an empty matrix.
    #[must_use]
    pub(crate) fn pin_parsed_len(&self) -> usize {
        self.parsed_len
    }

    /// The pin matrix's column count: `parsed_len + 1` once the parse placed
    /// a key (`fill_matrix` sizes it so, with one reserved slot), and 0
    /// while it is empty (`phonetic_key_matrix.cpp:34-38`). The pin's
    /// `PhoneticTable::get_column_size` asserts `index < columns`
    /// (`phonetic_key_matrix.h:103`), so a read at or past this count aborts.
    #[must_use]
    pub(crate) fn pin_matrix_columns(&self) -> usize {
        if self.mode_has_keys() {
            self.pin_parsed_len() + 1
        } else {
            0
        }
    }

    /// Every key of the pin matrix's column `column`, in the order the pin's
    /// `get_item` reads them: the real keys in placement order, then the zero
    /// key. Empty at or past [`Self::pin_matrix_columns`], and for an empty
    /// column. Reads only, and asserts nothing.
    #[must_use]
    pub(crate) fn column_keys(&self, column: usize) -> Vec<KeySpan> {
        if column >= self.pin_matrix_columns() {
            return Vec::new();
        }
        self.matrix_columns().map_or_else(Vec::new, |columns| {
            columns
                .keys_at(column)
                .map(|key| KeySpan {
                    key: key.key(),
                    begin: crate::input::InputPos::new(key.syllable_start()),
                    end: crate::input::InputPos::new(key.end()),
                })
                .collect()
        })
    }

    /// The active parse mode's matrix keys in place, in input order. Plain
    /// full pinyin reads the session's scan-matrix keys, which the session
    /// builds once per input and option word; the index-parsed full pinyin,
    /// double pinyin and chewing modes read the matrix kept with the parse
    /// (`parse_matrix`), with the pin's fuzzy, resplit and divided additions.
    #[must_use]
    pub(crate) fn mode_key_source(&self) -> ModeKeys<'_> {
        // The three parsed modes keep the matrix the pin built at the parse,
        // with its fuzzy, resplit and divided additions, as plain full
        // pinyin's session does.
        if self.mode_parse.is_some() {
            return ModeKeys::Matrix(&self.parse_matrix);
        }
        ModeKeys::Session(self.session.matrix_keys())
    }

    /// Lookup byte offset → character count within `phrase` in the
    /// instance's active parse mode — the `pinyin_get_character_offset` /
    /// `zhuyin_get_character_offset` law over
    /// `Self::mode_input`'s dispatch: plain full pinyin walks the
    /// session's own scan matrix; the other modes walk their parse's keys
    /// over the stored original input. The first result is the character
    /// count on success, or `None` on refusal. `law` selects the
    /// calling facade's zero-key rule. The second result says whether
    /// the walk ran and the C facade must write its output parameter.
    ///
    /// # Errors
    ///
    /// Forwards [`EngineError`] where the pin asserts and the dictionary's
    /// backend failure.
    pub(crate) fn character_offset(
        &self,
        phrase: &crate::dictionary::vocab::PhraseText,
        offset: usize,
        law: Law,
    ) -> crate::editor::engine::CharacterOffset {
        let Some(source) = self.span_source() else {
            return self.session.character_offset_with_walk(phrase, offset, law);
        };
        let columns = crate::editor::engine::matrix_columns(
            source.input,
            source.parsed,
            self.parse_matrix.iter().copied(),
            source.separators,
        );
        crate::editor::engine::character_offset_walk(
            columns.as_ref(),
            self.session.dictionary(),
            phrase,
            offset,
            law,
        )
    }

    /// The pin's matrix columns for the active parse mode, for
    /// `_remember_phrase_recur`'s walk; `None` is the empty matrix (a fresh
    /// instance, or a parse that placed no key).
    #[must_use]
    pub(crate) fn matrix_columns(&self) -> Option<crate::editor::engine::MatrixColumns> {
        let (input, separators) = self.mode_input();
        let parsed = self.pin_parsed_len();
        // The index-parsed full pinyin, double pinyin and chewing modes keep
        // the matrix the pin built at the parse, with its fuzzy alternatives;
        // plain full pinyin reads the session's scan matrix, which has them.
        if self.span_source().is_some() {
            crate::editor::engine::matrix_columns(
                input,
                parsed,
                self.parse_matrix.iter().copied(),
                separators,
            )
        } else {
            crate::editor::engine::matrix_columns(
                input,
                parsed,
                self.session.matrix_keys().iter(),
                separators,
            )
        }
    }

    /// The original-coordinate column table over the mode's keys.
    fn abi_columns(&self) -> AbiColumns<'_> {
        self.abi_columns_over(self.mode_key_source())
    }

    /// [`Self::abi_columns`] over keys already taken from
    /// [`Self::mode_key_source`] or [`Self::mode_key_list`].
    fn abi_columns_over<'a>(&'a self, keys: ModeKeys<'a>) -> AbiColumns<'a> {
        let (input, separators) = self.mode_input();
        AbiColumns {
            keys,
            input,
            separators,
            parsed_len: self.parsed_len,
        }
    }

    /// Packed key and raw rest for the two ABI accessor laws.
    ///
    /// # Errors
    /// Returns the pin's zhuyin zero-column assertion as an error.
    pub(crate) fn abi_key_at(&self, offset: usize, law: Law) -> Option<AbiItem> {
        let columns = self.abi_columns();
        if offset >= columns.len().saturating_sub(1) {
            return None;
        }
        // An empty column answers before `_check_offset` (`zhuyin.cpp:1895-1898`,
        // `:1917-1920`).
        let mut item = columns.get(offset)?;
        // The libpinyin glue discards the answer of `_check_offset` here
        // (`pinyin.cpp:2933`, `:2956`).
        assert!(
            law == Law::Pinyin || offset == 0 || !columns.packs_zero(offset - 1),
            "the pin asserts at zhuyin.cpp:1453"
        );
        if law == Law::Pinyin {
            let mut at = offset;
            while item.packed == 0 && at + 1 < columns.len() {
                at += 1;
                item = columns.get(at)?;
            }
        }
        Some(item)
    }

    /// Validate the caller's original column before any facade mapping.
    ///
    /// # Errors
    /// Returns out-of-range or the pin's zhuyin zero-column assertion.
    pub(crate) fn validate_abi_lookup_offset(&self, offset: usize, law: Law) -> usize {
        self.validate_abi_lookup_offset_in(self.mode_key_source(), offset, law)
    }

    fn validate_abi_lookup_offset_in(&self, keys: ModeKeys<'_>, offset: usize, law: Law) -> usize {
        let columns = self.abi_columns_over(keys);
        crate::editor::engine::check_lookup_offset_range(self.parsed_len, offset);
        if law == Law::Zhuyin {
            assert!(
                offset == 0 || !columns.packs_zero(offset - 1),
                "the pin asserts at zhuyin.cpp:1453"
            );
            return offset;
        }
        if columns.input.first() == Some(&b'\'') && columns.get(0).is_none() {
            // pinyin.cpp:2226 ignores _check_offset's Boolean result and
            // searches this original column, including leading empties.
            return offset;
        }
        self.validate_lookup_offset_impl(offset)
    }

    /// The lookup column of a candidate guess at the caller's `offset`.
    ///
    /// The pin's matrix holds `parsed_len + 1` columns, the last a
    /// reserved slot. `_check_offset` reads the column before the offset,
    /// and `get_column_size` asserts past the last column
    /// (`phonetic_key_matrix.h:103`). The two pins differ on that read:
    ///
    /// - Pinyin ignores `_check_offset`'s answer (`pinyin.cpp:2226`). An
    ///   offset one past the reserved slot is an ordinary lookup that
    ///   finds nothing, answered as the end-of-input lookup. A zero-key
    ///   column before the offset changes nothing.
    /// - Zhuyin asserts `zero_key != key` there (`zhuyin.cpp:1441-1456`,
    ///   via `:1495` and `:1558`).
    ///
    /// # Panics
    ///
    /// Panics for an offset past the reserved slot of the matrix, and under the
    /// libzhuyin law for a column that follows a lone zero key.
    // Out of line: it runs once for each guess. Inlined into the lookup, it changed the
    // code of that hot caller, and the typing workload ran 0.07% more instructions.
    #[inline(never)]
    pub(crate) fn candidate_lookup_column(&self, offset: usize, law: Law) -> usize {
        assert!(
            offset <= self.pin_matrix_columns(),
            "the pin asserts at phonetic_key_matrix.h:103"
        );
        // The libpinyin glue goes on at the offset one past the reserved slot
        // (`pinyin.cpp:2226`): an ordinary lookup that finds nothing, answered as the
        // end-of-input lookup.
        let offset = if law == Law::Pinyin && offset == self.parsed_len + 1 {
            self.parsed_len
        } else {
            offset
        };
        self.validate_abi_lookup_offset(offset, law)
    }

    /// Facade-specific left movement, retaining zhuyin.cpp:2019's typo.
    ///
    /// # Errors
    /// Returns the pin's zero-column assertion as an error.
    pub(crate) fn abi_left_offset(&self, offset: usize, law: Law) -> usize {
        if law == Law::Pinyin {
            return self.left_offset_impl(offset);
        }
        let columns = self.abi_columns();
        crate::editor::engine::check_lookup_offset_range(self.parsed_len, offset);
        // `_check_offset(matrix, offset)` (`zhuyin.cpp:1998`).
        assert!(
            offset == 0 || !columns.packs_zero(offset - 1),
            "the pin asserts at zhuyin.cpp:1453"
        );
        let mut left = offset.saturating_sub(1);
        while left > 0 && columns.get(left).is_none_or(|item| item.end != offset) {
            left -= 1;
        }
        // The pin normalizes offset, not left. Validate the unnormalized left
        // (`zhuyin.cpp:2020`).
        assert!(
            left == 0 || !columns.packs_zero(left - 1),
            "the pin asserts at zhuyin.cpp:1453"
        );
        left
    }

    /// The key the pin's `get_pinyin_key`/`get_zhuyin_key` family answers
    /// at `offset`.
    ///
    /// The pin's three steps: refuse `offset >= matrix.size() - 1` (the
    /// reserved slot), refuse an empty column, then skip forward over
    /// columns holding one lone zero key — a consumed `'` separator —
    /// and the answer is that column's first item.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn key_at(&self, offset: usize) -> Option<KeyAt> {
        let AbiItem { packed, begin, end } = self.abi_key_at(offset, Law::Pinyin)?;
        if packed == 0 {
            return None;
        }
        let keys = self.mode_key_source();
        (keys.first_at_or_after(begin)..keys.len())
            .map(|index| keys.get(index))
            .take_while(|key| key.begin == begin)
            .find(|key| key.end == end)
    }
}

/// A matrix key as the getters render it.
fn matrix_key_at(key: MatrixKey) -> KeyAt {
    KeyAt {
        text: key.key().pinyin_spelling(),
        chewing: key.key(),
        tone: key.tone(),
        begin: key.syllable_start(),
        end: key.end(),
    }
}

#[cfg(test)]
mod tests;
