//! Phrase tokens and dictionary entries shared by the engine and its models.
//! [`PhraseText`] retains phrase text as UTF-8 or stored UCS-4 words.

pub use crate::dictionary::ucs4::PhraseText;
#[cfg(test)]
pub(crate) use crate::input::syllable_key::SYLLABLE_KEY_COUNT;
pub(crate) use crate::input::syllable_key::{SyllableKey, fuzzy};
pub(crate) use crate::input::syllable_key::{fuzzy_chewing_finals, fuzzy_chewing_initials};

// PHRASE_MASK, novel_types.h:41.
/// Mask for the low 24 bits that select a phrase slot in its library.
pub const PHRASE_MASK: u32 = 0x00FF_FFFF;

// PHRASE_INDEX_LIBRARY_MASK, novel_types.h:42.
/// Mask for bits 24 through 27 that select a phrase library.
pub const PHRASE_INDEX_LIBRARY_MASK: u32 = 0x0F00_0000;

// PHRASE_INDEX_LIBRARY_COUNT, novel_types.h:43.
/// Number of addressable phrase libraries.
pub const PHRASE_LIBRARY_COUNT: u8 = 16;

// MAX_PHRASE_LENGTH, novel_types.h:119; pinyin.cpp:639–644,3678.
/// Maximum number of keys in a phrase lookup. Import accepts fewer than this many UCS-4
/// words, with at least one word and one key per word.
pub const MAX_PHRASE_LENGTH: usize = 16;

// null_token, novel_types.h:121.
/// Token denoting the absence of a phrase.
pub const NULL_TOKEN: u32 = 0;

// sentence_start, novel_types.h:122.
/// Predecessor token of the first phrase in a sentence.
pub const SENTENCE_START: u32 = 1;

// TSI_DICTIONARY, novel_types.h:155 (the value of GB_DICTIONARY).
/// The default library that a libzhuyin context cannot unload (`zhuyin.cpp:383-385`).
pub(crate) const TSI_DICTIONARY: u8 = 1;

// GBK_DICTIONARY, novel_types.h:156.
/// The one default library that a libpinyin context can unload (`pinyin.cpp:468-470`).
pub(crate) const GBK_DICTIONARY: u8 = 2;

// ADDON_DICTIONARY, novel_types.h:159; addon.bin is a USER_FILE entry. See
// docs/design/conversion.md#window-scan and docs/design/conversion.md#addon-promotion.
/// Destination library for a chosen addon phrase promoted into the default dictionary.
pub const ADDON_DICTIONARY: u8 = 5;

// NETWORK_DICTIONARY, novel_types.h:160.
/// Library for network phrases.
pub const NETWORK_DICTIONARY: u8 = 6;

// USER_DICTIONARY, novel_types.h:161; docs/design/dictionary.md#the-user-store.
/// Library for user phrases.
pub const USER_DICTIONARY: u8 = 7;

// PHRASE_INDEX_LIBRARY_INDEX, novel_types.h:44.
/// Extracts the library index from bits 24 through 27 of a [`PhraseToken`].
#[must_use]
pub const fn phrase_index_library_index(token: u32) -> u8 {
    ((token & PHRASE_INDEX_LIBRARY_MASK) >> 24) as u8
}

// PHRASE_INDEX_MAKE_TOKEN, novel_types.h:45–46.
/// Builds a [`PhraseToken`] from the low four bits of the library index and the low 24
/// bits of the slot.
#[must_use]
pub const fn phrase_index_make_token(phrase_index: u8, token: u32) -> u32 {
    (((phrase_index as u32) << 24) & PHRASE_INDEX_LIBRARY_MASK) | (token & PHRASE_MASK)
}

// phrase_token_t is guint32, novel_types.h:33,41–46.
/// Identifies a dictionary phrase in the dictionary and language model. Use
/// [`phrase_index_library_index`] to extract the library and [`phrase_index_make_token`]
/// to combine it with a slot.
pub type PhraseToken = u32;

/// One dictionary hit: a phrase and the token that scores it.
///
/// The entry does not restate how many keys it covers. A lookup is made for an
/// exact key slice, so the caller already knows.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PhraseEntry {
    token: PhraseToken,
    text: PhraseText,
    /// Pronunciation possibility `(matched, total)` over the phrase item's
    /// stored pronunciations: the fraction of
    /// the item's pronunciation frequency that spells the looked-up key
    /// sequence. `None` when the backend carries no per-pronunciation
    /// counts (the candidate scan never reads it; only the sentence
    /// trellis does).
    pronunciation: Option<(u64, u64)>,
}

impl PhraseEntry {
    /// Builds an entry.
    ///
    /// Phrase text is a [`PhraseText`]: ordinary hits are one to four CJK
    /// scalars and stay inline (no heap). Callers may pass a [`String`],
    /// `&str`, `CompactString`, or [`PhraseText`].
    #[must_use]
    pub fn new(token: PhraseToken, text: impl Into<PhraseText>) -> Self {
        Self {
            token,
            text: text.into(),
            pronunciation: None,
        }
    }

    /// The scoring token.
    #[must_use]
    pub const fn token(&self) -> PhraseToken {
        self.token
    }

    /// The phrase's outward text.
    #[must_use]
    pub fn text(&self) -> &PhraseText {
        &self.text
    }

    /// The outward text as `str`, when every stored word was a scalar
    /// value.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn text_str(&self) -> Option<&str> {
        self.text.as_str()
    }

    /// The item's stored character count, from the text's own hint.
    #[must_use]
    pub(crate) fn phrase_length(&self) -> usize {
        self.text.phrase_length()
    }

    /// The pronunciation possibility `(matched, total)`, when the backend
    /// carries per-pronunciation counts.
    ///
    /// Upstream's `get_pronunciation_possibility`
    /// (`storage/phrase_index.h:129-160`): matched-pronunciation frequency
    /// over the item's total. `None` means no discount — the possibility
    /// is 1.
    #[must_use]
    pub const fn pronunciation_possibility(&self) -> Option<(u64, u64)> {
        self.pronunciation
    }

    /// Sets the matched and total pronunciation counts. [`Self::new`] leaves these counts
    /// unset.
    #[must_use]
    pub const fn with_pronunciation_possibility(mut self, matched: u64, total: u64) -> Self {
        self.set_pronunciation_possibility(matched, total);
        self
    }

    /// Replaces the pronunciation possibility of an existing entry.
    pub(crate) const fn set_pronunciation_possibility(&mut self, matched: u64, total: u64) {
        self.pronunciation = Some((matched, total));
    }

    /// Consumes the entry and returns its phrase text.
    #[must_use]
    pub(crate) fn into_text(self) -> PhraseText {
        self.text
    }
}

#[cfg(test)]
mod tests;
