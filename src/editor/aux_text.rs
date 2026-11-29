//! Auxiliary text rendered from the shared parse matrix.
//!
//! The pin keeps one `PhoneticKeyMatrix` per instance, whichever parser
//! filled it, and all three auxiliary-text functions read that matrix:
//! `pinyin_get_full_pinyin_auxiliary_text`, `_double_pinyin_` and
//! `_chewing_auxiliary_text` differ only in how they cut a key that the
//! cursor splits and in whether the keys are spelled in pinyin or zhuyin
//! (`pinyin.cpp:3295-3576`). So after a full-pinyin parse the double and
//! chewing functions answer `true` with the same keys, and after a double
//! or chewing parse so does the full one.
//!
//! [`SharedMatrix`] rebuilds the part of that matrix those functions read —
//! one column per input byte, a key at the column where it begins, a zero
//! key at each `'` and at the last column (`fill_matrix`,
//! `phonetic_key_matrix.cpp:27-80`) — from whichever parse the instance
//! holds, and the three renderers are ports of the pin's loops.
//!
//! Where the pin asserts (`pinyin.cpp:3311`, `:3353`, `:3410`, `:3467`,
//! `:3545`: a column without a key at an offset the loop reads) or aborts
//! (`:3488`: a double-pinyin cursor three or more bytes into a key) the
//! renderers return `None`, and the facade methods abort the process before
//! rendering where the pin does.

use crate::editor::cursor::KeyAt;
use crate::editor::instance::{InstanceState, InstanceView};
use crate::input::OptionBits;
use crate::input::graph::SegmentGraph;
use crate::input::parser::{ChewingKey, FullPinyinIndexParse, KeyText, ZhuyinParse};

/// Which spelling the prefix and postfix keys take.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spelling {
    /// `ChewingKey::get_pinyin_string`, tone digit appended.
    Pinyin,
    /// `ChewingKey::get_zhuyin_string`, tone mark appended.
    Zhuyin,
}

/// The sink of one rendering. The renderers write the prefix, then the middle, then
/// the postfix: the order of the pin's final `g_strconcat(prefix, middle, postfix,
/// NULL)` (`pinyin.cpp:3431`, `:3509`, `:3569`). A failed write is kept for the end.
struct Out<'a, W: core::fmt::Write> {
    sink: &'a mut W,
    failed: bool,
}

impl<'a, W: core::fmt::Write> Out<'a, W> {
    const fn new(sink: &'a mut W) -> Self {
        Self {
            sink,
            failed: false,
        }
    }

    fn text(&mut self, text: &str) {
        self.failed |= self.sink.write_str(text).is_err();
    }

    fn key(&mut self, key: KeyText) {
        self.failed |= write!(self.sink, "{key}").is_err();
    }

    fn finish(self) -> core::fmt::Result {
        if self.failed {
            Err(core::fmt::Error)
        } else {
            Ok(())
        }
    }
}

/// A sink that keeps nothing: a rendering that only checks the walk.
struct Discard;

impl core::fmt::Write for Discard {
    fn write_str(&mut self, _: &str) -> core::fmt::Result {
        Ok(())
    }
}

/// One key of the matrix: the key itself and its byte span in the input.
struct MatrixKey {
    key: ChewingKey,
    begin: usize,
    end: usize,
}

/// What a column of the matrix holds (`get_column_size`, `get_item(.., 0)`).
#[derive(Clone, Copy)]
enum Column {
    /// Size 0: inside a key, or before the first one.
    Empty,
    /// The zero key: a `'`, or the reserved last column.
    Zero,
    /// A key, by index.
    Key(usize),
}

/// The matrix the auxiliary-text functions read.
struct SharedMatrix {
    keys: Vec<MatrixKey>,
    columns: Vec<Column>,
    parsed_len: usize,
}

impl SharedMatrix {
    /// The matrix of the instance's current parse, whatever mode made it;
    /// `None` where the pin's matrix is empty (`fill_matrix` clears it for
    /// a parse without keys, `phonetic_key_matrix.cpp:34-38`) or a key has
    /// no spelling.
    fn of<
        S: std::borrow::Borrow<InstanceState>,
        E: std::borrow::Borrow<crate::editor::engine::SessionState>,
    >(
        view: &InstanceView<'_, S, E>,
    ) -> Option<Self> {
        let keys = if view.double_parse().is_some() {
            Vec::new()
        } else {
            view.mode_key_list()
        };
        Self::of_keys(view, &keys)
    }

    /// [`Self::of`] over the key list [`InstanceView::mode_key_list`] gave for the
    /// current parse. Double pinyin reads its parse's keys instead.
    fn of_keys<
        S: std::borrow::Borrow<InstanceState>,
        E: std::borrow::Borrow<crate::editor::engine::SessionState>,
    >(
        core: &InstanceView<'_, S, E>,
        keys: &[KeyAt],
    ) -> Option<Self> {
        let parsed_len = core.parsed_len();
        let mut placed = Vec::new();
        if let Some(parse) = core.double_parse() {
            // `mode_key_list` leaves the double-pinyin tone out; the key
            // carries it (`ChewingKey::m_tone`).
            for key in parse.keys() {
                place_key(
                    &mut placed,
                    parsed_len,
                    key.key().text(),
                    key.tone(),
                    key.start(),
                    key.end(),
                )?;
            }
        } else {
            for key in keys {
                place_key(
                    &mut placed,
                    parsed_len,
                    key.text,
                    key.tone,
                    key.begin,
                    key.end,
                )?;
            }
        }
        let keys = placed;
        if keys.is_empty() {
            return None;
        }
        let mut columns = vec![Column::Empty; parsed_len + 1];
        // Several keys can begin at one byte (the divided, resplit and fuzzy
        // alternatives); the pin's renderers read the column's first item
        // (`get_item(column, 0)`), so the first key placed there stays.
        for (index, key) in keys.iter().enumerate() {
            if let Some(slot) = columns.get_mut(key.begin)
                && matches!(slot, Column::Empty)
            {
                *slot = Column::Key(index);
            }
        }
        // The zero keys: one per `'` between two keys, and every byte from
        // the last key to the reserved last column.
        let mut previous_end = None;
        for key in &keys {
            if let Some(range) = previous_end.and_then(|end| columns.get_mut(end..key.begin)) {
                range.fill(Column::Zero);
            }
            previous_end = Some(key.end);
        }
        if let Some(range) = previous_end.and_then(|end| columns.get_mut(end..=parsed_len)) {
            range.fill(Column::Zero);
        }
        Some(Self {
            keys,
            columns,
            parsed_len,
        })
    }

    fn size(&self) -> usize {
        self.columns.len()
    }

    /// `_compute_pinyin_start` (`pinyin.cpp:2903-2919`): skips the zero
    /// keys at the start of `offset`, never past the last column.
    fn pinyin_start(&self, offset: usize) -> usize {
        let mut start = offset;
        while start + 1 < self.size() && matches!(self.columns[start], Column::Zero) {
            start += 1;
        }
        start
    }

    /// The key a column starts, `None` where the column has none.
    fn key_at(&self, offset: usize) -> Option<&MatrixKey> {
        match self.columns.get(offset)? {
            Column::Key(index) => Some(&self.keys[*index]),
            Column::Empty | Column::Zero => None,
        }
    }

    fn spell(key: &MatrixKey, spelling: Spelling) -> KeyText {
        match spelling {
            Spelling::Pinyin => key.key.pinyin_text(),
            Spelling::Zhuyin => key.key.zhuyin_text(),
        }
    }

    /// `_get_aux_text_prefix` (`pinyin.cpp:3295-3335`): the keys that end
    /// at or before the cursor.
    fn prefix<W: core::fmt::Write>(
        &self,
        cursor: usize,
        spelling: Spelling,
        out: &mut Out<'_, W>,
    ) -> Option<()> {
        let mut offset = 0;
        while offset < self.size() {
            offset = self.pinyin_start(offset);
            if self.size() - 1 == offset {
                break;
            }
            let key = self.key_at(offset)?;
            if cursor < key.end {
                break;
            }
            out.key(Self::spell(key, spelling));
            out.text(" ");
            offset = key.end;
        }
        Some(())
    }

    /// `_get_aux_text_postfix` (`pinyin.cpp:3337-3379`): the keys that
    /// begin at or after the cursor.
    fn postfix<W: core::fmt::Write>(
        &self,
        cursor: usize,
        spelling: Spelling,
        out: &mut Out<'_, W>,
    ) -> Option<()> {
        let mut offset = 0;
        while offset < self.size() {
            offset = self.pinyin_start(offset);
            if self.size() - 1 == offset {
                break;
            }
            let key = self.key_at(offset)?;
            if cursor > key.begin {
                offset = key.end;
                continue;
            }
            out.key(Self::spell(key, spelling));
            out.text(" ");
            offset = key.end;
        }
        Some(())
    }

    /// `pinyin_get_full_pinyin_auxiliary_text`'s body
    /// (`pinyin.cpp:3381-3438`).
    fn full<W: core::fmt::Write>(&self, cursor: usize, out: &mut Out<'_, W>) -> Option<()> {
        let cursor = cursor.min(self.parsed_len);
        self.prefix(cursor, Spelling::Pinyin, out)?;
        let mut middle = None;
        let mut offset = 0;
        while offset < self.size() {
            let newoffset = self.pinyin_start(offset);
            // At the pinyin boundary of the user input.
            if offset <= cursor && cursor <= newoffset {
                out.text("|");
                middle = Some(());
                break;
            }
            offset = newoffset;
            let key = self.key_at(offset)?;
            // In the middle of a key.
            if key.begin < cursor && cursor < key.end {
                let pinyin = compact_str::format_compact!("{}", key.key.pinyin_text());
                let len = cursor - key.begin;
                // `g_strndup(pinyin, len)` and `pinyin + len`: the pinyin
                // spelling is ASCII, so the scalar cut is the byte cut.
                let (left, right) = split_zhuyin(&pinyin, len);
                out.text(left);
                out.text("|");
                out.text(right);
                out.text(" ");
                middle = Some(());
                break;
            }
            offset = key.end;
        }
        // The pin's final `g_strconcat(prefix, middle, postfix, NULL)` stops
        // at a NULL middle and drops the postfix. `middle` is always set
        // before the walk can end: every step leaves the cursor inside the
        // current span or advances a span that ends at or before it, so the
        // walk meets the boundary test or a containing key first. A matrix
        // that breaks that invariant is the pin's
        // `assert(get_column_size(offset) >= 1)`, not a NULL concat.
        middle?;
        self.postfix(cursor, Spelling::Pinyin, out)
    }

    /// `pinyin_get_double_pinyin_auxiliary_text`'s body
    /// (`pinyin.cpp:3440-3516`): a key the cursor splits is cut into its
    /// shengmu and yunmu, one or two bytes in; further in, the pin aborts.
    fn double<W: core::fmt::Write>(&self, cursor: usize, out: &mut Out<'_, W>) -> Option<()> {
        let cursor = cursor.min(self.parsed_len);
        self.prefix(cursor, Spelling::Pinyin, out)?;
        let mut middle = None;
        let mut offset = 0;
        while offset < self.size() {
            // At the boundary.
            if cursor == offset {
                out.text("|");
                middle = Some(());
                break;
            }
            let (begin, end, key) = self.span_at(offset)?;
            let Some(key) = key.filter(|_| begin < cursor && cursor < end) else {
                offset = end;
                continue;
            };
            let shengmu = key.key.shengmu_string();
            let yunmu = key.key.yunmu_string();
            match cursor - begin {
                1 => {
                    out.text(shengmu);
                    out.text("|");
                    out.text(yunmu);
                }
                2 => {
                    out.text(shengmu);
                    out.text(yunmu);
                    out.text("|");
                }
                // `default: abort();` (`pinyin.cpp:3488`).
                _ => std::process::abort(),
            }
            if let Some(digit) = tone_digit(key.key) {
                out.text(digit.encode_utf8(&mut [0; 4]));
            }
            out.text(" ");
            middle = Some(());
            break;
        }
        // `middle` is reached exactly as in `full`; the pin's NULL-stop is
        // the same unreachable concat, not a rendering branch.
        middle?;
        self.postfix(cursor, Spelling::Pinyin, out)
    }

    /// `pinyin_get_chewing_auxiliary_text`'s body (`pinyin.cpp:3518-3576`):
    /// the zhuyin spelling cut by scalar, `g_utf8_substring(zhuyin, len,
    /// end)` for the right half. The cut point is the raw byte delta used
    /// as a scalar index; see [`split_zhuyin`].
    fn chewing<W: core::fmt::Write>(&self, cursor: usize, out: &mut Out<'_, W>) -> Option<()> {
        let cursor = cursor.min(self.parsed_len);
        self.prefix(cursor, Spelling::Zhuyin, out)?;
        let mut middle = None;
        let mut offset = 0;
        while offset < self.size() {
            if cursor == offset {
                out.text("|");
                middle = Some(());
                break;
            }
            let (begin, end, key) = self.span_at(offset)?;
            let Some(key) = key.filter(|_| begin < cursor && cursor < end) else {
                offset = end;
                continue;
            };
            let zhuyin = compact_str::format_compact!("{}", key.key.zhuyin_text());
            let (left, right) = split_zhuyin(&zhuyin, cursor - begin);
            out.text(left);
            out.text("|");
            out.text(right);
            out.text(" ");
            middle = Some(());
            break;
        }
        middle?;
        self.postfix(cursor, Spelling::Zhuyin, out)
    }

    /// The span a column starts, with its key; a zero key spans one byte.
    fn span_at(&self, offset: usize) -> Option<(usize, usize, Option<&MatrixKey>)> {
        match self.columns.get(offset)? {
            Column::Key(index) => {
                let key = &self.keys[*index];
                Some((key.begin, key.end, Some(key)))
            }
            Column::Zero => Some((offset, offset + 1, None)),
            Column::Empty => None,
        }
    }
}

/// The pin's `g_utf8_substring(zhuyin, 0, split)` and
/// `g_utf8_substring(zhuyin, split, end)` pair: a scalar-index cut of a
/// zhuyin spelling. `split` is the raw-input byte delta, which the pin
/// passes as a character offset. At or past the spelling's last scalar the
/// right half is empty — the visible result of the second substring
/// starting at the terminator. Past that scalar the pin's
/// `g_utf8_offset_to_pointer` walks off the allocation; this
/// cut stays at the string's end instead.
fn split_zhuyin(spelling: &str, split: usize) -> (&str, &str) {
    let end = spelling
        .char_indices()
        .nth(split)
        .map_or(spelling.len(), |(offset, _)| offset);
    spelling.split_at(end)
}

/// Places the key spelled `text` over `begin..end` when the span lies
/// inside the parsed bytes; `None` when the text has no spelling, which
/// ends the matrix build.
fn place_key(
    placed: &mut Vec<MatrixKey>,
    parsed_len: usize,
    text: &str,
    tone: u8,
    begin: usize,
    end: usize,
) -> Option<()> {
    if end <= parsed_len && begin < end {
        placed.push(MatrixKey {
            key: ChewingKey::from_pinyin(text)?.with_tone(tone),
            begin,
            end,
        });
    }
    Some(())
}

/// The tone digit `%d` appends, for tones 1 to 5.
fn tone_digit(key: ChewingKey) -> Option<char> {
    match key.tone {
        tone @ 1..=5 => char::from_digit(u32::from(tone), 10),
        _ => None,
    }
}

/// A key's spelling as `ChewingKey::get_pinyin_string` renders it
/// (`chewing_key.cpp:47-58`): the canonical table spelling with the tone
/// digit appended for a non-zero tone.
const fn toned(text: &'static str, tone: u8) -> KeyText {
    if tone == 0 {
        KeyText::Plain(text)
    } else {
        KeyText::Digit(text, tone)
    }
}

/// Lays out `(display, start, end)` keys as space-separated spellings with
/// `|` at `cursor`; a cursor inside a key cuts its spelling at the byte
/// distance from the key start. Every full-pinyin spelling is ASCII, so the
/// byte cut is the character cut.
fn keys_aux_text<W: core::fmt::Write>(
    keys: impl IntoIterator<Item = (KeyText, usize, usize)>,
    cursor: usize,
    out: &mut Out<'_, W>,
) {
    let mut inserted = false;

    for (display, start, end) in keys {
        if !inserted && cursor <= start {
            out.text("|");
            inserted = true;
            out.key(display);
            out.text(" ");
        } else if !inserted && cursor < end {
            let display = compact_str::format_compact!("{display}");
            let split = (cursor - start).min(display.len());
            out.text(&display[..split]);
            out.text("|");
            out.text(&display[split..]);
            out.text(" ");
            inserted = true;
        } else {
            out.key(display);
            out.text(" ");
        }
    }

    if !inserted {
        out.text("|");
    }
}

/// Aux text for the full-pinyin index schemes: walks the stored parse's
/// raw spans, rendering each key's canonical spelling plus its tone digit.
fn full_index_aux_text<W: core::fmt::Write>(
    input: &str,
    parse: &FullPinyinIndexParse,
    cursor: usize,
    out: &mut Out<'_, W>,
) {
    let parsed_len = parse.consumed().min(input.len());
    keys_aux_text(
        parse
            .keys()
            .iter()
            .map(|key| (toned(key.canonical(), key.tone()), key.start(), key.end())),
        cursor.min(parsed_len),
        out,
    );
}

/// Formats the parsed prefix of `raw` the way the pinned C++ backend does:
/// space-separated syllable spellings with `|` at the byte cursor.
///
/// The selected keys come from [`SegmentGraph::fewest_keys`] with incomplete
/// edges admitted, so `nih` renders `ni h` and the initial-only tail stays
/// visible. Apostrophes are never rendered: a cursor on the apostrophe byte
/// or on the following key start both land on that key's `syllable_start`
/// (`ni'hao` cursor 2 and 3 both render `ni |hao `).
fn full_aux_text<W: core::fmt::Write>(
    raw: &[u8],
    parsed_len: usize,
    cursor: usize,
    options: OptionBits,
    out: &mut Out<'_, W>,
) -> Option<()> {
    let parsed = &raw[..parsed_len.min(raw.len())];
    let cursor = cursor.min(parsed.len());
    let graph = SegmentGraph::build_with_options(parsed, options)?;
    let keys = graph.fewest_keys(options);
    // A leading separator leaves the first column empty. The pin's
    // prefix walk asserts there (074a2219 pinyin.cpp:3307-3311).
    assert!(
        keys.first()?.syllable_start() == 0,
        "the pin asserts at pinyin.cpp:3311"
    );
    // Carrying the tone digit keeps raw and canonical lengths equal on
    // HANYU under USE_TONE, which is the invariant that holds the #130 aux
    // over-read closed; the clamp in the cut is the belt, not the excuse.
    keys_aux_text(
        keys.into_iter().map(|edge| {
            (
                toned(edge.key().text(), edge.tone()),
                edge.syllable_start(),
                edge.to(),
            )
        }),
        cursor,
        out,
    );
    Some(())
}

fn chewing_aux_text<W: core::fmt::Write>(
    input: &str,
    parse: &ZhuyinParse,
    parsed_len: usize,
    cursor: usize,
    out: &mut Out<'_, W>,
) {
    let parsed_len = parsed_len.min(input.len());
    let cursor = cursor.min(parsed_len);
    let keys = parse.keys();

    // The prefix.
    for item in keys {
        if cursor < item.end() {
            break;
        }
        out.key(item.display_text());
        out.text(" ");
    }

    // The middle.
    let mut wrote_middle = false;
    let mut offset = 0;
    for item in keys {
        if cursor == offset {
            out.text("|");
            wrote_middle = true;
            break;
        }

        let begin = item.start();
        let end = item.end();
        if begin < cursor && cursor < end {
            let display = compact_str::format_compact!("{}", item.display_text());
            let (left, right) = split_zhuyin(&display, cursor - begin);
            out.text(left);
            out.text("|");
            out.text(right);
            out.text(" ");
            wrote_middle = true;
            break;
        }
        offset = end;
    }
    if !wrote_middle {
        out.text("|");
    }

    // The postfix.
    for item in keys {
        if cursor > item.start() {
            continue;
        }
        out.key(item.display_text());
        out.text(" ");
    }
}

impl<
    S: std::borrow::Borrow<InstanceState>,
    E: std::borrow::Borrow<crate::editor::engine::SessionState>,
> InstanceView<'_, S, E>
{
    /// Renders the instance's shared matrix. A matrix the renderer then refuses
    /// is the pin's abort — `pinyin.cpp:3311` (`assert(get_column_size(offset)
    /// >= 1)`) or `:3488` (`abort()` for a cut past two bytes) — and the process
    /// aborts there; no matrix is the silent `false`.
    fn render_shared<W: core::fmt::Write>(
        &self,
        out: &mut Out<'_, W>,
        render: impl FnOnce(&SharedMatrix, &mut Out<'_, W>) -> Option<()>,
    ) -> bool {
        let Some(matrix) = SharedMatrix::of(self) else {
            return false;
        };
        assert!(
            render(&matrix, out).is_some(),
            "the pin asserts at pinyin.cpp:3311"
        );
        true
    }

    /// The index-based full-pinyin renderer walks the stored parser keys.
    /// Check the corresponding parse-time matrix for the pin's aborts first
    /// (`pinyin.cpp:3311`).
    fn abort_on_full_walk(&self, cursor: usize) {
        assert!(
            !SharedMatrix::of(self)
                .is_some_and(|matrix| matrix.full(cursor, &mut Out::new(&mut Discard)).is_none()),
            "the pin asserts at pinyin.cpp:3311"
        );
    }

    /// Writes the text of `pinyin_get_full_pinyin_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3381-3438`) into `sink`: the prefix, the middle, then the postfix.
    /// `plain_options` is the option word of the last plain full-pinyin parse.
    /// `Ok(false)` is an empty key matrix, with nothing written.
    ///
    /// # Errors
    ///
    /// Returns the sink's error.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts.
    pub(crate) fn full_pinyin_aux_text(
        &self,
        cursor: usize,
        plain_options: OptionBits,
        sink: &mut impl core::fmt::Write,
    ) -> Result<bool, core::fmt::Error> {
        // Upstream returns false with an allocated empty string when
        // the matrix is empty — no parse, or a parse that placed no key
        // (`pinyin.cpp:3382-3386`).
        if self.parsed_len() == 0 {
            return Ok(false);
        }
        let mut out = Out::new(sink);
        let written = if let Some(parse) = self.full_parse() {
            if !self.mode_has_keys() {
                return Ok(false);
            }
            self.abort_on_full_walk(cursor);
            full_index_aux_text(self.parse_input(), parse, cursor, &mut out);
            true
        } else if self.double_parse().is_some() || self.zhuyin_parse().is_some() {
            // A double or chewing parse filled the matrix; the pin renders it
            // all the same.
            self.render_shared(&mut out, |m, out| m.full(cursor, out))
        } else {
            // The pin uses the matrix made by the last parse. A context
            // option write or candidate refresh does not replace those keys
            // (pinyin.cpp:1299-1306, 1497-1524, 3381-3438).
            full_aux_text(
                self.session.raw_input(),
                self.parsed_len(),
                cursor,
                plain_options,
                &mut out,
            )
            .is_some()
        };
        out.finish()?;
        Ok(written)
    }

    /// Writes the text of `pinyin_get_double_pinyin_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3441-3515`) into `sink`. `Ok(false)` is an empty key matrix.
    ///
    /// # Errors
    ///
    /// Returns the sink's error.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts. A split beyond the
    /// two bytes of a double-pinyin syllable also aborts.
    pub(crate) fn double_pinyin_aux_text(
        &self,
        cursor: usize,
        sink: &mut impl core::fmt::Write,
    ) -> Result<bool, core::fmt::Error> {
        // Upstream returns false with an allocated empty string when
        // the matrix is empty (pinyin.cpp:3442-3445).
        if !self.mode_has_keys() {
            return Ok(false);
        }
        // The pin renders the shared matrix whichever parser filled it.
        // The keys of a double-pinyin parse carry their tone, which the
        // renderer appends after a cut key.
        let mut out = Out::new(sink);
        let written = self.render_shared(&mut out, |m, out| m.double(cursor, out));
        out.finish()?;
        Ok(written)
    }

    /// Writes the text of `pinyin_get_chewing_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3518-3576`) into `sink`. `Ok(false)` is an empty key matrix.
    ///
    /// # Errors
    ///
    /// Returns the sink's error.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts.
    pub(crate) fn chewing_aux_text(
        &self,
        cursor: usize,
        sink: &mut impl core::fmt::Write,
    ) -> Result<bool, core::fmt::Error> {
        if !self.mode_has_keys() {
            return Ok(false);
        }
        let mut out = Out::new(sink);
        let written = match self.zhuyin_parse() {
            Some(parse) => {
                chewing_aux_text(
                    self.parse_input(),
                    parse,
                    self.parsed_len(),
                    cursor,
                    &mut out,
                );
                true
            }
            // Another parser filled the matrix; the pin renders it all the
            // same.
            None => self.render_shared(&mut out, |m, out| m.chewing(cursor, out)),
        };
        out.finish()?;
        Ok(written)
    }
}

#[cfg(test)]
mod tests;
