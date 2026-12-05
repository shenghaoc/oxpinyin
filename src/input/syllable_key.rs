//! Syllable keys: the dense inventory that the parsers and the decoder share.

use core::fmt;

use crate::input::options::OptionBits;
use crate::input::parser::{Completeness, PhoneticKey};
use crate::input::syllables::{
    FULL_PINYIN_SYLLABLE_COUNT, INCOMPLETE_PINYIN_KEY_COUNT, INCOMPLETE_PINYIN_KEYS,
    OPTION_ONLY_COMPLETE_SYLLABLE_COUNT, OPTION_ONLY_COMPLETE_SYLLABLES,
    ZHUYIN_ONLY_COMPLETE_SYLLABLE_COUNT, ZHUYIN_ONLY_COMPLETE_SYLLABLES, full_pinyin_syllable,
    option_alias_canonical,
};
use crate::input::syllables::{
    FULL_PINYIN_SYLLABLE_MAP, INCOMPLETE_PINYIN_KEY_MAP, OPTION_ONLY_COMPLETE_SYLLABLE_MAP,
    ZHUYIN_ONLY_COMPLETE_SYLLABLE_MAP,
};

/// Number of dense table keys. Packed matrix alternatives are outside this inventory.
pub(crate) const SYLLABLE_KEY_COUNT: usize = FULL_PINYIN_SYLLABLE_COUNT
    + INCOMPLETE_PINYIN_KEY_COUNT
    + OPTION_ONLY_COMPLETE_SYLLABLE_COUNT
    + ZHUYIN_ONLY_COMPLETE_SYLLABLE_COUNT;

include!(concat!(env!("OUT_DIR"), "/chewing_keys.rs"));

const _: () = assert!(CHEWING_KEYS.len() == SYLLABLE_KEY_COUNT);

/// A decoder key drawn from the syllable inventory or from a matrix substitution.
///
/// The 440 dense IDs address complete full-pinyin spellings, initial-only keys,
/// option-only targets and Zhuyin-only syllables in that order. These IDs round-trip
/// through [`Self::from_index`]. A matrix alternative without a table row holds packed
/// elements, has empty text and counts as [`Completeness::Complete`].
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SyllableKey(u16);

impl SyllableKey {
    /// Looks up an exact complete pinyin spelling or an initial-only key. No option is
    /// required for an exact initial. Parsers decide whether to admit it. Case, tone digits
    /// and fuzzy spellings are not normalized.
    #[must_use]
    pub fn from_text(text: &str) -> Option<Self> {
        FULL_PINYIN_SYLLABLE_MAP.get(text).map_or_else(
            || {
                INCOMPLETE_PINYIN_KEY_MAP.get(text).and_then(|&index| {
                    Self::from_index(FULL_PINYIN_SYLLABLE_COUNT + usize::from(index))
                })
            },
            |&index| Self::from_index(usize::from(index)),
        )
    }

    // content_table provides canonical spellings; pinyin_index supplies spelling aliases,
    // pinyin_parser2.cpp:38–57,114–147.
    /// Looks up a canonical spelling, including the option-only correction targets and
    /// Zhuyin-only syllables. `Self::from_option_text` also accepts enabled pinyin spelling
    /// aliases.
    #[must_use]
    pub fn from_canonical_text(text: &str) -> Option<Self> {
        if let Some(&index) = FULL_PINYIN_SYLLABLE_MAP.get(text) {
            return Self::from_index(usize::from(index));
        }
        if let Some(&index) = INCOMPLETE_PINYIN_KEY_MAP.get(text) {
            return Self::from_index(FULL_PINYIN_SYLLABLE_COUNT + usize::from(index));
        }
        let option_start = FULL_PINYIN_SYLLABLE_COUNT + INCOMPLETE_PINYIN_KEY_COUNT;
        if let Some(&index) = OPTION_ONLY_COMPLETE_SYLLABLE_MAP.get(text) {
            return Self::from_index(option_start + usize::from(index));
        }
        let zhuyin_start = option_start + OPTION_ONLY_COMPLETE_SYLLABLE_COUNT;
        ZHUYIN_ONLY_COMPLETE_SYLLABLE_MAP
            .get(text)
            .and_then(|&index| Self::from_index(zhuyin_start + usize::from(index)))
    }

    /// The key a stored [`PhoneticKey`] names, decoded from its initial,
    /// middle and final fields through the pin's `chewing_key_table`
    /// (`chewing_key.cpp:29-36` at 074a2219), tone ignored.
    ///
    /// Every key a pin parser can write is a `content_table` row
    /// (`pinyin_parser2.cpp:114`, `:146`; `zhuyin_parser2.cpp:95`), and
    /// every row has a key here, so no pin-written key is left out,
    /// including the option-only `eng`/`nun` and the zhuyin-only `den`.
    /// `None` for the zero key and for fields the table marks invalid,
    /// including final alternates the pin appends to the matrix.
    #[must_use]
    pub(crate) fn from_chewing_key(key: PhoneticKey) -> Option<Self> {
        if key.table_index() == 0 {
            return None;
        }
        Self::from_canonical_text(key.pinyin_spelling())
    }

    // The final swap appends without a table check, phonetic_key_matrix.cpp:287–306.
    /// Keeps the phonetic fields of a matrix substitution even if they have no canonical
    /// spelling. Table keys use dense IDs and other alternatives use a tagged, tone-zero
    /// packed key.
    #[must_use]
    pub fn from_matrix_key(key: PhoneticKey) -> Self {
        Self::from_chewing_key(key).unwrap_or_else(|| Self(0x8000 | key.with_tone(0).to_packed()))
    }

    /// Returns the key for `text` under parser option bits.
    ///
    /// Exact spellings work without an option. Correction aliases and the
    /// parser-table ambiguity aliases are admitted only when their bit is set.
    #[must_use]
    pub(crate) fn from_option_text(text: &str, options: OptionBits) -> Option<Self> {
        Self::from_option_text_with_distance(text, options).map(|(key, _)| key)
    }

    // pinyin_index_item_t::m_distance, pinyin_parser2.h:45 and pinyin_parser2.cpp:147. The
    // correction rows and the sua and zua ambiguity aliases in pinyin_parser_table.h:9–673
    // carry distance one.
    /// Looks up an option-enabled spelling and its correction distance. An exact spelling has
    /// distance zero. An enabled spelling alias has distance one.
    #[must_use]
    pub(crate) fn from_option_text_with_distance(
        text: &str,
        options: OptionBits,
    ) -> Option<(Self, u8)> {
        if let Some(key) = Self::from_text(text) {
            return Some((key, 0));
        }
        let canonical = option_alias_canonical(text, options)?;
        Self::from_canonical_text(canonical).map(|key| (key, 1))
    }

    /// Returns the key with dense id `index`, or `None` when out of range.
    #[must_use]
    pub fn from_index(index: usize) -> Option<Self> {
        if index >= SYLLABLE_KEY_COUNT {
            return None;
        }
        u16::try_from(index).ok().map(Self)
    }

    /// The dense table id, or a tagged packed value for a matrix alternate.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Returns the lowercase ASCII spelling, or an empty string for a matrix key without a
    /// spelling row.
    #[must_use]
    pub fn text(self) -> &'static str {
        if self.0 & 0x8000 != 0 {
            return self.chewing_key().text();
        }
        let index = self.index();
        if let Some(syllable) = full_pinyin_syllable(index) {
            return syllable;
        }
        let incomplete_start = FULL_PINYIN_SYLLABLE_COUNT;
        if let Some(key) = INCOMPLETE_PINYIN_KEYS.get(index - incomplete_start) {
            return key;
        }
        let option_start = FULL_PINYIN_SYLLABLE_COUNT + INCOMPLETE_PINYIN_KEY_COUNT;
        if let Some(syllable) = OPTION_ONLY_COMPLETE_SYLLABLES.get(index - option_start) {
            return syllable;
        }
        let zhuyin_start = option_start + OPTION_ONLY_COMPLETE_SYLLABLE_COUNT;
        ZHUYIN_ONLY_COMPLETE_SYLLABLES
            .get(index - zhuyin_start)
            .copied()
            .unwrap_or_default()
    }

    /// Returns the phonetic elements stored for this syllable or packed matrix alternative.
    #[must_use]
    pub fn chewing_key(self) -> PhoneticKey {
        if self.0 & 0x8000 != 0 {
            PhoneticKey::from_packed(self.0)
        } else {
            CHEWING_KEYS[self.index()]
        }
    }

    /// Whether this key is a complete syllable or an initial-only key.
    #[must_use]
    pub const fn completeness(self) -> Completeness {
        if self.0 & 0x8000 != 0 {
            return Completeness::Complete;
        }
        if self.index() < FULL_PINYIN_SYLLABLE_COUNT
            || self.index() >= FULL_PINYIN_SYLLABLE_COUNT + INCOMPLETE_PINYIN_KEY_COUNT
        {
            Completeness::Complete
        } else {
            Completeness::Partial
        }
    }
}

pub(crate) use fuzzy::{fuzzy_chewing_finals, fuzzy_chewing_initials};

pub(crate) mod fuzzy {
    use super::{FUZZY_FINALS, OptionBits, PhoneticKey};

    /// Initial swaps only; the matrix applies these to its column snapshot.
    #[must_use]
    pub fn fuzzy_chewing_initials(key: PhoneticKey, options: OptionBits) -> Vec<PhoneticKey> {
        let mut initials = Vec::new();
        for (bit, a, b) in [
            (OptionBits::PINYIN_AMB_C_CH, "c", "ch"),
            (OptionBits::PINYIN_AMB_Z_ZH, "z", "zh"),
            (OptionBits::PINYIN_AMB_S_SH, "s", "sh"),
            (OptionBits::PINYIN_AMB_L_R, "l", "r"),
            (OptionBits::PINYIN_AMB_L_N, "l", "n"),
            (OptionBits::PINYIN_AMB_F_H, "f", "h"),
            (OptionBits::PINYIN_AMB_G_K, "g", "k"),
        ] {
            if !options.contains(bit) {
                continue;
            }
            if let (Some(a), Some(b)) = (PhoneticKey::from_pinyin(a), PhoneticKey::from_pinyin(b)) {
                for (from, to) in [(a.initial, b.initial), (b.initial, a.initial)] {
                    if key.initial == from {
                        let mut alternate = key;
                        alternate.initial = to;
                        if alternate.table_index() != 0 {
                            initials.push(alternate);
                        }
                    }
                }
            }
        }
        initials
    }

    /// Final swaps only, including combinations with no syllable-table row.
    #[must_use]
    pub fn fuzzy_chewing_finals(source: PhoneticKey, options: OptionBits) -> Vec<PhoneticKey> {
        let mut out = Vec::new();
        for (bit, a, b) in FUZZY_FINALS {
            if !options.contains(bit) {
                continue;
            }
            for (from, to) in [(a, b), (b, a)] {
                if source.final_ == from {
                    let mut alternate = source;
                    alternate.final_ = to;
                    out.push(alternate);
                }
            }
        }
        out
    }
}

/// The final swaps of `fuzzy_syllable_step`
/// (`phonetic_key_matrix.cpp:301-306`), as `ChewingFinal` values
/// (`chewing_enum.h:67-68`, `:73-74`, `:80-81`). `in` and `ing` are no
/// syllables of their own, so their finals cannot come from a spelling.
const FUZZY_FINALS: [(OptionBits, u8, u8); 3] = [
    (OptionBits::PINYIN_AMB_AN_ANG, 3, 4),
    (OptionBits::PINYIN_AMB_EN_ENG, 9, 10),
    (OptionBits::PINYIN_AMB_IN_ING, 16, 17),
];

impl fmt::Display for SyllableKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.text())
    }
}
