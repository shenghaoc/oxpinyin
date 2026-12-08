//! The batch-parse seams and one-key probes over the core parsers.

use crate::input::OptionBits;
use crate::input::corrections::{ChewingCorrections, PinyinCorrections};
use crate::input::full_pinyin_index::parse_full_pinyin_index_with_options;
use crate::input::graph::ExactSegment;
use crate::input::parser::{
    DoublePinyinKey, DoublePinyinParser, FullPinyinParser, PhoneticKey, ZhuyinKey, ZhuyinParser,
};
use crate::input::syllable_key::SyllableKey;

use crate::editor::engine::MatrixKey;
use crate::editor::error::ParseError;
use crate::editor::instance::{InstanceState, InstanceView, ModeParse};

/// The per-key view [`exact_input`] needs: the resolved syllable and its
/// tone.
pub(crate) trait ExactKey {
    /// The full-pinyin key this scheme key resolved to.
    fn key(&self) -> SyllableKey;
    /// The tone consumed with the key, `0` when toneless.
    fn tone(&self) -> u8;
}

impl ExactKey for ZhuyinKey {
    fn key(&self) -> SyllableKey {
        ZhuyinKey::key(self)
    }
    fn tone(&self) -> u8 {
        ZhuyinKey::tone(self)
    }
}

impl ExactKey for DoublePinyinKey {
    fn key(&self) -> SyllableKey {
        DoublePinyinKey::key(*self)
    }
    fn tone(&self) -> u8 {
        DoublePinyinKey::tone(*self)
    }
}

/// Builds the exact-decoder input for a scheme parse: the `'`-joined
/// full-pinyin text plus one [`ExactSegment`] per key over that text.
///
/// The session's graph then carries exactly the scheme parser's keys —
/// the pinyin inventory never re-segments the joined spelling (upstream's
/// decoder receives the parser's `ChewingKey`s;
/// `docs/design/input.md#zhuyin`).
#[must_use]
pub(crate) fn exact_input(keys: &[impl ExactKey]) -> (String, Vec<ExactSegment>) {
    let mut text = String::new();
    let mut segments = Vec::with_capacity(keys.len());
    for key in keys {
        if !text.is_empty() {
            text.push('\'');
        }
        let start = text.len();
        text.push_str(key.key().text());
        segments.push(ExactSegment::new(start, text.len(), key.key(), key.tone()));
    }
    (text, segments)
}

/// `FullPinyinParser2::parse_one_key` (`pinyin_parser2.cpp:164-214` at
/// 074a2219) over a scheme index: an apostrophe is the assert shape,
/// returned as `None` here for the C adapters to abort on; under `USE_TONE` a trailing `1..5`
/// is the tone, which `FORCE_TONE` then requires; the remaining spelling
/// must be one row of the index exactly, and the key is the row's
/// canonical syllable with that tone.
fn parse_one_scheme_key(
    options: OptionBits,
    input: &str,
    index: crate::input::parser::FullPinyinIndex,
) -> Option<PhoneticKey> {
    if input.contains('\'') {
        return None;
    }
    let (spelling, tone) = crate::input::parser::split_tone(options, input)?;
    let canonical = index.canonical(spelling)?;
    let mut key = PhoneticKey::from_pinyin(canonical)?;
    key.tone = tone;
    Some(key)
}

impl<
    S: std::borrow::Borrow<InstanceState>,
    E: std::borrow::Borrow<crate::editor::engine::SessionState>,
> InstanceView<'_, S, E>
{
    /// The one-key full-pinyin probe — the `parse_full_pinyin` law. The
    /// two facades' pins differ in exactly one bit, which
    /// [`PinyinCorrections`] names. `None` is upstream's `false`.
    #[must_use]
    pub(crate) fn parse_one_full_pinyin(
        &self,
        text: &str,
        corrections: PinyinCorrections,
    ) -> Option<PhoneticKey> {
        let options = match corrections {
            PinyinCorrections::FromOptions => self.options(),
            PinyinCorrections::Masked => self.options() - OptionBits::PINYIN_CORRECT_ALL,
        };
        // The probe runs on the context's live full-pinyin parser, whose
        // index `pinyin_set_full_pinyin_scheme` swaps
        // (`FullPinyinParser2::set_scheme`, `pinyin_parser2.cpp:383-401`
        // at 074a2219): under LUOMA / SECONDARY_ZHUYIN the spelling is
        // looked up in that scheme's table — plain rows, no option gating
        // — and the key is the canonical syllable's (issue #547).
        if let Some(index) = self.live.full_scheme.index() {
            return parse_one_scheme_key(options, text, index);
        }
        FullPinyinParser::parse_one_key(options, text)
    }

    /// The live double-pinyin parser: the live scheme, with its fallback
    /// table suppressed after an out-of-enum set.
    fn live_double_parser(&self) -> DoublePinyinParser {
        let parser = DoublePinyinParser::with_scheme(self.live.double_scheme);
        if self.live.double_fallback_cleared {
            parser.with_fallback_suppressed()
        } else {
            parser
        }
    }

    /// The one-key double-pinyin probe — pinyin-facade-only, over the
    /// live double scheme and the raw option word. `None` is upstream's
    /// `false`.
    #[must_use]
    pub(crate) fn parse_one_double_pinyin(&self, text: &str) -> Option<PhoneticKey> {
        self.live_double_parser()
            .parse_one_key(self.options(), text.as_bytes())
    }

    /// Parses one chewing key with the live scheme and the facade's correction options.
    #[must_use]
    pub(crate) fn parse_one_zhuyin(
        &self,
        text: &str,
        corrections: ChewingCorrections,
    ) -> Option<PhoneticKey> {
        let options = corrections.apply(self.options());
        ZhuyinParser::with_scheme(self.live.zhuyin_scheme).parse_one_key(options, text.as_bytes())
    }

    /// The zhuyin symbol(s) one keystroke maps to — the mapping half of
    /// `in_chewing_keyboard`, both facades' law: the live scheme's
    /// symbols under the live `USE_TONE` flag, appended to `out`. No symbol
    /// means the key is not on the keyboard (`in_chewing_keyboard`'s `false`).
    pub(crate) fn in_keyboard(&self, key: u8, out: &mut impl Extend<&'static str>) {
        let use_tone = self.options().contains(OptionBits::USE_TONE);
        ZhuyinParser::with_scheme(self.live.zhuyin_scheme).symbols_into(key, use_tone, out);
    }
}

impl<
    S: std::borrow::BorrowMut<InstanceState>,
    E: std::borrow::BorrowMut<crate::editor::engine::SessionState>,
> InstanceView<'_, S, E>
{
    /// The pinyin full-pinyin batch parse. Its parse-time matrix applies
    /// resplit, inner split and fuzzy expansion (`pinyin.cpp:1514-1520`
    /// at 074a2219).
    ///
    /// Returns the original-input bytes consumed, 0 on failure or empty
    /// input.
    pub(crate) fn parse_full_more(&mut self, text: &str) -> Result<usize, ParseError> {
        self.parse_full_more_with_splits(text, true)
    }

    /// The zhuyin full-pinyin batch parse. Its parse-time matrix applies
    /// fuzzy expansion after the fill (`zhuyin.cpp:1036-1038` at 074a2219).
    ///
    /// Returns the original-input bytes consumed, 0 on failure or empty
    /// input.
    pub(crate) fn parse_full_more_zhuyin(&mut self, text: &str) -> Result<usize, ParseError> {
        self.parse_full_more_with_splits(text, false)
    }

    fn parse_full_more_with_splits(
        &mut self,
        text: &str,
        divided: bool,
    ) -> Result<usize, ParseError> {
        self.begin_parse();
        if text.is_empty() {
            // fill_matrix clears the old matrix before testing keys->len
            // (074a2219, phonetic_key_matrix.cpp:34-38). Keep sentence
            // results until the next guess, but replace the session input.
            let _ = self.session.replace_raw("");
            return Ok(0);
        }
        if let Some(index) = self.live.full_scheme.index() {
            let parsed =
                parse_full_pinyin_index_with_options(text.as_bytes(), self.options(), index);
            // The session reads the consumed original bytes with each key
            // at its own span, as plain full pinyin does: the parser is
            // the Hanyu one over another index (`set_scheme`,
            // `pinyin_parser2.cpp:383-401` at 074a2219), so `fill_matrix`
            // places keys and `'` zero keys at the same original columns
            // (`phonetic_key_matrix.cpp:52-79`).
            let consumed = text.get(..parsed.consumed()).unwrap_or(text);
            let segments: Vec<_> = parsed
                .keys()
                .iter()
                .filter_map(|key| {
                    SyllableKey::from_canonical_text(key.canonical()).map(|syllable| {
                        ExactSegment::new(key.start(), key.end(), syllable, key.tone())
                    })
                })
                .collect();
            if !segments.is_empty() {
                self.session.replace_raw_full_pinyin(consumed, &segments)?;
            }
            self.parsed_len = parsed.consumed();
            let keys: Vec<_> = parsed
                .keys()
                .iter()
                .map(|key| {
                    let chewing = PhoneticKey::from_pinyin(key.canonical()).unwrap_or_default();
                    MatrixKey::from_chewing(chewing.with_tone(key.tone()), key.start(), key.end())
                })
                .collect();
            self.keep_parse(text, ModeParse::Full(parsed), &keys, divided);
            return Ok(self.parsed_len);
        }
        let replaced = self.session.replace_raw(text);
        let consumed = if replaced.is_ok() {
            self.session.full_parsed_len()
        } else {
            0
        };
        self.parsed_len = consumed;
        replaced.map(|()| consumed).map_err(ParseError::from)
    }

    /// Stores `parse` and its input, and builds the pin's parse-time
    /// matrix from the parser's `keys` under the options in force now:
    /// `fill_matrix`, then `resplit_step` and `inner_split_step` when
    /// `divided` (pinyin's full-pinyin entry point, `pinyin.cpp:1514-1520`),
    /// then `fuzzy_syllable_step`. The remember walk reads the matrix
    /// later, whatever the options have become since.
    fn keep_parse(&mut self, text: &str, parse: ModeParse, keys: &[MatrixKey], divided: bool) {
        text.clone_into(&mut self.parse_input);
        self.mode_parse = Some(parse);
        self.parse_matrix =
            crate::editor::engine::parse_time_keys(keys, self.parsed_len, self.options(), divided);
    }

    /// The chewing batch parse with the facade's [`ChewingCorrections`].
    ///
    /// Returns the original-input bytes consumed, 0 on failure or empty
    /// input.
    pub(crate) fn parse_chewing_more(
        &mut self,
        text: &str,
        corrections: ChewingCorrections,
    ) -> Result<usize, ParseError> {
        self.begin_parse();
        // The pin fills and fuzzes with the live context word before a
        // sentence guess (pinyin.cpp:1589-1604, zhuyin.cpp:1061-1076); the
        // session binds under that word.

        let parser = ZhuyinParser::with_scheme(self.live.zhuyin_scheme);
        let parsed = parser.parse_with_options(text.as_bytes(), corrections.apply(self.options()));

        if text.is_empty() {
            // The same fill_matrix empty-input law as full pinyin.
            let _ = self.session.replace_raw("");
            self.parsed_len = 0;
            return Ok(0);
        }

        let (full, segments) = exact_input(parsed.keys());
        if !full.is_empty() {
            self.session.replace_raw_exact(&full, &segments)?;
        }

        self.parsed_len = parsed.consumed();
        let keys: Vec<_> = parsed.keys().iter().map(zhuyin_matrix_key).collect();
        self.keep_parse(text, ModeParse::Zhuyin(parsed), &keys, false);
        Ok(self.parsed_len)
    }

    /// The double-pinyin batch parse, for the pinyin facade only (libzhuyin
    /// has no double-pinyin surface): parse through the live scheme under the
    /// full option word, with the session under that same word, then drive
    /// the decoder with the exact segments.
    ///
    /// Returns the original-input bytes consumed, 0 on failure or empty
    /// input.
    pub(crate) fn parse_double_more(&mut self, text: &str) -> Result<usize, ParseError> {
        self.begin_parse();
        // Match fill-then-fuzzy under the whole context word, which the
        // session binds under (pinyin.cpp:1543-1559, pin 074a2219).

        let parsed = self
            .live_double_parser()
            .parse_with_options(text.as_bytes(), self.options());

        if text.is_empty() {
            // The same fill_matrix empty-input law as full pinyin.
            let _ = self.session.replace_raw("");
            self.parsed_len = 0;
            return Ok(0);
        }

        let (full, segments) = exact_input(parsed.keys());
        if !full.is_empty() {
            self.session.replace_raw_exact(&full, &segments)?;
        }

        self.parsed_len = parsed.consumed();
        let keys: Vec<_> = parsed.keys().iter().map(double_matrix_key).collect();
        self.keep_parse(text, ModeParse::Double(parsed), &keys, false);
        Ok(self.parsed_len)
    }
}

/// The longest prefix of `bytes` that is UTF-8. The pin's parsers read bytes, so the keys
/// before an invalid sequence stand, and what follows it is never parsed.
pub(crate) fn utf8_prefix(bytes: &[u8]) -> &str {
    match core::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => core::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default(),
    }
}

/// A zhuyin parser key as a matrix key: its chewing key under its tone.
fn zhuyin_matrix_key(key: &ZhuyinKey) -> MatrixKey {
    MatrixKey::from_chewing(
        key.key().chewing_key().with_tone(key.tone()),
        key.start(),
        key.end(),
    )
}

/// A double-pinyin parser key as a matrix key: its chewing key under its
/// tone.
fn double_matrix_key(key: &DoublePinyinKey) -> MatrixKey {
    MatrixKey::from_chewing(
        key.key().chewing_key().with_tone(key.tone()),
        key.start(),
        key.end(),
    )
}

#[cfg(test)]
mod tests;
