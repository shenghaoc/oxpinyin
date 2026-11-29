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
use crate::input::parser::{ChewingKey, FullPinyinIndexParse, ZhuyinParse};

/// Which spelling the prefix and postfix keys take.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spelling {
    /// `ChewingKey::get_pinyin_string`, tone digit appended.
    Pinyin,
    /// `ChewingKey::get_zhuyin_string`, tone mark appended.
    Zhuyin,
}

/// An auxiliary text as the pin's final `g_strconcat(prefix, middle,
/// postfix, NULL)` receives it (`pinyin.cpp:3431`, `:3509`, `:3569`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuxText {
    /// The keys before the cursor, each followed by a space.
    pub prefix: String,
    /// The cursor mark, or the key it splits.
    pub middle: String,
    /// The keys after the cursor, each followed by a space.
    pub postfix: String,
}

impl std::fmt::Display for AuxText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}{}{}", self.prefix, self.middle, self.postfix)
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

    fn spell(key: &MatrixKey, spelling: Spelling) -> String {
        match spelling {
            Spelling::Pinyin => key.key.pinyin_text().to_string(),
            Spelling::Zhuyin => key.key.zhuyin_text().to_string(),
        }
    }

    /// `_get_aux_text_prefix` (`pinyin.cpp:3295-3335`): the keys that end
    /// at or before the cursor.
    fn prefix(&self, cursor: usize, spelling: Spelling) -> Option<String> {
        let mut out = String::new();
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
            out.push_str(&Self::spell(key, spelling));
            out.push(' ');
            offset = key.end;
        }
        Some(out)
    }

    /// `_get_aux_text_postfix` (`pinyin.cpp:3337-3379`): the keys that
    /// begin at or after the cursor.
    fn postfix(&self, cursor: usize, spelling: Spelling) -> Option<String> {
        let mut out = String::new();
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
            out.push_str(&Self::spell(key, spelling));
            out.push(' ');
            offset = key.end;
        }
        Some(out)
    }

    /// `pinyin_get_full_pinyin_auxiliary_text`'s body
    /// (`pinyin.cpp:3381-3438`).
    fn full(&self, cursor: usize) -> Option<AuxText> {
        let cursor = cursor.min(self.parsed_len);
        let prefix = self.prefix(cursor, Spelling::Pinyin)?;
        let postfix = self.postfix(cursor, Spelling::Pinyin)?;
        let mut middle = None;
        let mut offset = 0;
        while offset < self.size() {
            let newoffset = self.pinyin_start(offset);
            // At the pinyin boundary of the user input.
            if offset <= cursor && cursor <= newoffset {
                middle = Some("|".to_owned());
                break;
            }
            offset = newoffset;
            let key = self.key_at(offset)?;
            // In the middle of a key.
            if key.begin < cursor && cursor < key.end {
                let pinyin = key.key.pinyin_text().to_string();
                let len = cursor - key.begin;
                // `g_strndup(pinyin, len)` and `pinyin + len`: the pinyin
                // spelling is ASCII, so the scalar cut is the byte cut.
                let (left, right) = split_zhuyin(&pinyin, len);
                middle = Some(format!("{left}|{right} "));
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
        let middle = middle?;
        Some(AuxText {
            prefix,
            middle,
            postfix,
        })
    }

    /// `pinyin_get_double_pinyin_auxiliary_text`'s body
    /// (`pinyin.cpp:3440-3516`): a key the cursor splits is cut into its
    /// shengmu and yunmu, one or two bytes in; further in, the pin aborts.
    fn double(&self, cursor: usize) -> Option<AuxText> {
        let cursor = cursor.min(self.parsed_len);
        let prefix = self.prefix(cursor, Spelling::Pinyin)?;
        let postfix = self.postfix(cursor, Spelling::Pinyin)?;
        let mut middle = None;
        let mut offset = 0;
        while offset < self.size() {
            // At the boundary.
            if cursor == offset {
                middle = Some("|".to_owned());
                break;
            }
            let (begin, end, key) = self.span_at(offset)?;
            let Some(key) = key.filter(|_| begin < cursor && cursor < end) else {
                offset = end;
                continue;
            };
            let shengmu = key.key.shengmu_string();
            let yunmu = key.key.yunmu_string();
            let mut text = match cursor - begin {
                1 => format!("{shengmu}|{yunmu}"),
                2 => format!("{shengmu}{yunmu}|"),
                _ => return None,
            };
            if let Some(digit) = tone_digit(key.key) {
                text.push(digit);
            }
            text.push(' ');
            middle = Some(text);
            break;
        }
        // `middle` is reached exactly as in `full`; the pin's NULL-stop is
        // the same unreachable concat, not a rendering branch.
        let middle = middle?;
        Some(AuxText {
            prefix,
            middle,
            postfix,
        })
    }

    /// `pinyin_get_chewing_auxiliary_text`'s body (`pinyin.cpp:3518-3576`):
    /// the zhuyin spelling cut by scalar, `g_utf8_substring(zhuyin, len,
    /// end)` for the right half. The cut point is the raw byte delta used
    /// as a scalar index; see [`split_zhuyin`].
    fn chewing(&self, cursor: usize) -> Option<AuxText> {
        let cursor = cursor.min(self.parsed_len);
        let prefix = self.prefix(cursor, Spelling::Zhuyin)?;
        let postfix = self.postfix(cursor, Spelling::Zhuyin)?;
        let mut middle = None;
        let mut offset = 0;
        while offset < self.size() {
            if cursor == offset {
                middle = Some("|".to_owned());
                break;
            }
            let (begin, end, key) = self.span_at(offset)?;
            let Some(key) = key.filter(|_| begin < cursor && cursor < end) else {
                offset = end;
                continue;
            };
            let zhuyin = key.key.zhuyin_text().to_string();
            let (left, right) = split_zhuyin(&zhuyin, cursor - begin);
            middle = Some(format!("{left}|{right} "));
            break;
        }
        let middle = middle?;
        Some(AuxText {
            prefix,
            middle,
            postfix,
        })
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
fn toned(text: &str, tone: u8) -> String {
    if tone == 0 {
        text.to_owned()
    } else {
        format!("{text}{tone}")
    }
}

/// Lays out `(display, start, end)` keys as space-separated spellings with
/// `|` at `cursor`; a cursor inside a key cuts its spelling at the byte
/// distance from the key start. Every full-pinyin spelling is ASCII, so the
/// byte cut is the character cut.
fn keys_aux_text(keys: impl IntoIterator<Item = (String, usize, usize)>, cursor: usize) -> AuxText {
    let mut aux = AuxText::default();
    let mut inserted = false;

    for (display, start, end) in keys {
        if !inserted && cursor <= start {
            aux.middle.push('|');
            inserted = true;
            aux.postfix.push_str(&display);
            aux.postfix.push(' ');
        } else if !inserted && cursor < end {
            let split = (cursor - start).min(display.len());
            aux.middle.push_str(&display[..split]);
            aux.middle.push('|');
            aux.middle.push_str(&display[split..]);
            aux.middle.push(' ');
            inserted = true;
        } else {
            let part = if inserted {
                &mut aux.postfix
            } else {
                &mut aux.prefix
            };
            part.push_str(&display);
            part.push(' ');
        }
    }

    if !inserted {
        aux.middle.push('|');
    }
    aux
}

/// Aux text for the full-pinyin index schemes: walks the stored parse's
/// raw spans, rendering each key's canonical spelling plus its tone digit.
fn full_index_aux_text(input: &str, parse: &FullPinyinIndexParse, cursor: usize) -> AuxText {
    let parsed_len = parse.consumed().min(input.len());
    keys_aux_text(
        parse
            .keys()
            .iter()
            .map(|key| (toned(key.canonical(), key.tone()), key.start(), key.end())),
        cursor.min(parsed_len),
    )
}

/// Formats the parsed prefix of `raw` the way the pinned C++ backend does:
/// space-separated syllable spellings with `|` at the byte cursor.
///
/// The selected keys come from [`SegmentGraph::fewest_keys`] with incomplete
/// edges admitted, so `nih` renders `ni h` and the initial-only tail stays
/// visible. Apostrophes are never rendered: a cursor on the apostrophe byte
/// or on the following key start both land on that key's `syllable_start`
/// (`ni'hao` cursor 2 and 3 both render `ni |hao `).
fn full_aux_text(
    raw: &str,
    parsed_len: usize,
    cursor: usize,
    options: OptionBits,
) -> Option<AuxText> {
    let parsed = &raw[..parsed_len.min(raw.len())];
    let cursor = cursor.min(parsed.len());
    let graph = SegmentGraph::build_with_options(parsed.as_bytes(), options)?;
    let keys = graph.fewest_keys(options);
    if keys.first()?.syllable_start() != 0 {
        // A leading separator leaves the first column empty. The pin's
        // prefix walk asserts there (074a2219 pinyin.cpp:3307-3311).
        std::process::abort();
    }
    // Carrying the tone digit keeps raw and canonical lengths equal on
    // HANYU under USE_TONE, which is the invariant that holds the #130 aux
    // over-read closed; the clamp in the cut is the belt, not the excuse.
    Some(keys_aux_text(
        keys.into_iter().map(|edge| {
            (
                toned(edge.key().text(), edge.tone()),
                edge.syllable_start(),
                edge.to(),
            )
        }),
        cursor,
    ))
}

fn chewing_aux_text(input: &str, parse: &ZhuyinParse, parsed_len: usize, cursor: usize) -> AuxText {
    let parsed_len = parsed_len.min(input.len());
    let cursor = cursor.min(parsed_len);
    let keys = parse.keys();

    let mut prefix = String::new();
    for item in keys {
        if cursor < item.end() {
            break;
        }
        prefix.push_str(&item.display());
        prefix.push(' ');
    }

    let mut postfix = String::new();
    for item in keys {
        if cursor > item.start() {
            continue;
        }
        postfix.push_str(&item.display());
        postfix.push(' ');
    }

    let mut middle = String::new();
    let mut offset = 0;
    for item in keys {
        if cursor == offset {
            middle.push('|');
            break;
        }

        let begin = item.start();
        let end = item.end();
        if begin < cursor && cursor < end {
            let display = item.display();
            let (left, right) = split_zhuyin(&display, cursor - begin);
            middle.push_str(left);
            middle.push('|');
            middle.push_str(right);
            middle.push(' ');
            break;
        }
        offset = end;
    }
    if middle.is_empty() {
        middle.push('|');
    }

    AuxText {
        prefix,
        middle,
        postfix,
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
    /// aborts there; no matrix is the silent `None`.
    fn render_shared(
        &self,
        render: impl FnOnce(&SharedMatrix) -> Option<AuxText>,
    ) -> Option<AuxText> {
        let matrix = SharedMatrix::of(self)?;
        let Some(text) = render(&matrix) else {
            std::process::abort();
        };
        Some(text)
    }

    /// The index-based full-pinyin renderer walks the stored parser keys.
    /// Check the corresponding parse-time matrix for the pin's aborts first
    /// (`pinyin.cpp:3311`).
    fn abort_on_full_walk(&self, cursor: usize) {
        if SharedMatrix::of(self).is_some_and(|matrix| matrix.full(cursor).is_none()) {
            std::process::abort();
        }
    }

    /// The text of `pinyin_get_full_pinyin_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3381-3438`). `plain_options` is the option word of the last plain
    /// full-pinyin parse. `None` is an empty key matrix.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts.
    #[must_use]
    pub(crate) fn full_pinyin_aux_text(
        &self,
        cursor: usize,
        plain_options: OptionBits,
    ) -> Option<AuxText> {
        // Upstream returns false with an allocated empty string when
        // the matrix is empty — no parse, or a parse that placed no key
        // (`pinyin.cpp:3382-3386`).
        if self.parsed_len() == 0 {
            return None;
        }
        if let Some(parse) = self.full_parse() {
            if !self.mode_has_keys() {
                return None;
            }
            self.abort_on_full_walk(cursor);
            Some(full_index_aux_text(self.parse_input(), parse, cursor))
        } else if self.double_parse().is_some() || self.zhuyin_parse().is_some() {
            // A double or chewing parse filled the matrix; the pin renders it
            // all the same.
            self.render_shared(|m| m.full(cursor))
        } else {
            // The pin uses the matrix made by the last parse. A context
            // option write or candidate refresh does not replace those keys
            // (pinyin.cpp:1299-1306, 1497-1524, 3381-3438).
            full_aux_text(
                self.session.raw_input(),
                self.parsed_len(),
                cursor,
                plain_options,
            )
        }
    }

    /// The text of `pinyin_get_double_pinyin_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3441-3515`). `None` is an empty key matrix.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts. A split beyond the
    /// two bytes of a double-pinyin syllable also aborts.
    #[must_use]
    pub(crate) fn double_pinyin_aux_text(&self, cursor: usize) -> Option<AuxText> {
        // Upstream returns false with an allocated empty string when
        // the matrix is empty (pinyin.cpp:3442-3445).
        if !self.mode_has_keys() {
            return None;
        }
        // The pin renders the shared matrix whichever parser filled it.
        // The keys of a double-pinyin parse carry their tone, which the
        // renderer appends after a cut key.
        self.render_shared(|m| m.double(cursor))
    }

    /// The text of `pinyin_get_chewing_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3518-3576`). `None` is an empty key matrix.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts.
    #[must_use]
    pub(crate) fn chewing_aux_text(&self, cursor: usize) -> Option<AuxText> {
        if !self.mode_has_keys() {
            return None;
        }
        match self.zhuyin_parse() {
            Some(parse) => Some(chewing_aux_text(
                self.parse_input(),
                parse,
                self.parsed_len(),
                cursor,
            )),
            // Another parser filled the matrix; the pin renders it all the
            // same.
            None => self.render_shared(|m| m.chewing(cursor)),
        }
    }
}

#[cfg(test)]
mod tests;
