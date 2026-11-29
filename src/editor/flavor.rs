//! The two libraries that one engine serves: libpinyin and libzhuyin.

use crate::dictionary::user::DictionaryLaw;
use crate::editor::engine::Law;
use crate::input::OptionBits;
use crate::input::parser::{DoublePinyinScheme, FullPinyinScheme, ZhuyinScheme};

/// The option word and schemes of a context as one operation reads them.
#[derive(Clone, Copy, Debug)]
#[expect(unnameable_types, reason = "only the sealed half of `Flavor` names it")]
pub struct Live {
    /// The option word. The parsers read `FORCE_TONE`, `USE_TONE` and
    /// `PINYIN_INCOMPLETE` off it.
    pub(crate) options: OptionBits,
    /// The full-pinyin scheme.
    pub(crate) full_scheme: FullPinyinScheme,
    /// The double-pinyin scheme. Never [`DoublePinyinScheme::Customized`]: the pin
    /// aborts there.
    pub(crate) double_scheme: DoublePinyinScheme,
    /// Whether the double scheme's fallback table is suppressed — the pin's
    /// half-mutation (`pinyin_parser2.cpp:580` + `:614`): the out-of-enum setter arm
    /// sets it, and a valid-scheme store clears it.
    pub(crate) double_fallback_cleared: bool,
    /// The zhuyin scheme. Never [`ZhuyinScheme::StandardDvorak`]: the pin aborts there.
    pub(crate) zhuyin_scheme: ZhuyinScheme,
}

pub(crate) mod sealed {
    use super::{DictionaryLaw, FullPinyinScheme, Law, Live, OptionBits, ZhuyinScheme};

    /// The crate-private half of [`super::Flavor`]: what the engine and the user store
    /// read of a flavour.
    #[expect(
        unnameable_types,
        reason = "the supertrait seals `Flavor`: no type outside the crate implements it"
    )]
    pub trait Sealed: Sized {
        /// The schemes that a context of the library stores.
        type Schemes: Copy + core::fmt::Debug + Default;
        /// The law the engine follows.
        const LAW: Law;
        /// The law the dictionary layer follows.
        const DICTIONARY_LAW: DictionaryLaw;
        /// The option word of a new context: the value that the library's init stores.
        const DEFAULT_OPTIONS: OptionBits;
        /// The option word and schemes as the engine reads them.
        fn live(options: OptionBits, schemes: &Self::Schemes) -> Live;
        /// The full-pinyin scheme.
        fn full_scheme(schemes: &Self::Schemes) -> FullPinyinScheme;
        /// Stores the full-pinyin scheme.
        fn set_full_scheme(schemes: &mut Self::Schemes, scheme: FullPinyinScheme);
        /// Stores the zhuyin scheme.
        fn set_zhuyin_scheme(schemes: &mut Self::Schemes, scheme: ZhuyinScheme);
    }
}

/// One of the two libraries: [`Pinyin`] (libpinyin) or [`Zhuyin`] (libzhuyin).
///
/// The trait is sealed. A method that only one library has is an inherent method of
/// that flavour's [`Context`](crate::editor::Context) or
/// [`Session`](crate::editor::Session).
pub trait Flavor: sealed::Sealed + 'static {
    /// The kind of a candidate.
    type CandidateKind: Copy + core::fmt::Debug + Eq;
}

/// libpinyin.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pinyin {}

/// libzhuyin.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Zhuyin {}

/// The parse entry points of libpinyin.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PinyinInputMode {
    /// `pinyin_parse_more_full_pinyins`.
    FullPinyin,
    /// `pinyin_parse_more_double_pinyins`.
    DoublePinyin,
    /// `pinyin_parse_more_chewings`.
    Chewing,
}

/// The parse entry points of libzhuyin.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ZhuyinInputMode {
    /// `zhuyin_parse_more_full_pinyins`.
    FullPinyin,
    /// `zhuyin_parse_more_chewings`.
    Chewing,
}

/// The schemes of a libpinyin context. A new context has the header defaults: Hanyu
/// full pinyin, MS double pinyin and Standard zhuyin.
#[derive(Clone, Copy, Debug)]
#[expect(unnameable_types, reason = "only the sealed half of `Flavor` names it")]
pub struct PinyinSchemes {
    pub(crate) full: FullPinyinScheme,
    pub(crate) double: DoublePinyinScheme,
    pub(crate) double_fallback_cleared: bool,
    pub(crate) zhuyin: ZhuyinScheme,
}

impl Default for PinyinSchemes {
    fn default() -> Self {
        Self {
            full: FullPinyinScheme::Hanyu,
            double: DoublePinyinScheme::Ms,
            double_fallback_cleared: false,
            zhuyin: ZhuyinScheme::Standard,
        }
    }
}

/// The schemes of a libzhuyin context. A new context has the header defaults: Hanyu
/// full pinyin and Standard zhuyin.
#[derive(Clone, Copy, Debug)]
#[expect(unnameable_types, reason = "only the sealed half of `Flavor` names it")]
pub struct ZhuyinSchemes {
    pub(crate) full: FullPinyinScheme,
    pub(crate) zhuyin: ZhuyinScheme,
}

impl Default for ZhuyinSchemes {
    fn default() -> Self {
        Self {
            full: FullPinyinScheme::Hanyu,
            zhuyin: ZhuyinScheme::Standard,
        }
    }
}

impl sealed::Sealed for Pinyin {
    type Schemes = PinyinSchemes;
    const LAW: Law = Law::Pinyin;
    const DICTIONARY_LAW: DictionaryLaw = DictionaryLaw::Pinyin;
    // pinyin_init, pinyin.cpp:329.
    const DEFAULT_OPTIONS: OptionBits = OptionBits::USE_TONE;

    fn live(options: OptionBits, schemes: &PinyinSchemes) -> Live {
        Live {
            options,
            full_scheme: schemes.full,
            double_scheme: schemes.double,
            double_fallback_cleared: schemes.double_fallback_cleared,
            zhuyin_scheme: schemes.zhuyin,
        }
    }

    fn full_scheme(schemes: &PinyinSchemes) -> FullPinyinScheme {
        schemes.full
    }

    fn set_full_scheme(schemes: &mut PinyinSchemes, scheme: FullPinyinScheme) {
        schemes.full = scheme;
    }

    fn set_zhuyin_scheme(schemes: &mut PinyinSchemes, scheme: ZhuyinScheme) {
        schemes.zhuyin = scheme;
    }
}

/// The kind of a libpinyin candidate: each value of the pin's `lookup_candidate_type_t`
/// that a caller can read from a row (`pinyin.cpp:86-95` at 074a2219).
///
/// The pin's enum also has `ZOMBIE_CANDIDATE`. The pin gives that value to a duplicate
/// row and removes the row in the same call (`pinyin.cpp:2093-2152`), so no row that a
/// caller reads has it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PinyinCandidateKind {
    /// A sentence from the n-best results (`NBEST_MATCH_CANDIDATE`).
    NbestMatch,
    /// A phrase at the lookup offset (`NORMAL_CANDIDATE`).
    Normal,
    /// A successor of the prefix in the user bigram (`PREDICTED_BIGRAM_CANDIDATE`).
    PredictedBigram,
    /// A phrase that starts with the prefix (`PREDICTED_PREFIX_CANDIDATE`).
    PredictedPrefix,
    /// A phrase from an addon library (`ADDON_CANDIDATE`).
    Addon,
    /// A phrase longer than the input (`LONGER_CANDIDATE`).
    Longer,
    /// A punctuation after the prefix (`PREDICTED_PUNCTUATION_CANDIDATE`).
    PredictedPunctuation,
}

/// The kind of a libzhuyin candidate: each value of the pin's `lookup_candidate_type_t`
/// that a caller can read from a row (`zhuyin.cpp:70-75` at 074a2219).
///
/// The pin's enum also has `ZOMBIE_CANDIDATE`. The pin gives that value to a duplicate
/// row and removes the row in the same call (`zhuyin.cpp:1396-1430`), so no row that a
/// caller reads has it.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ZhuyinCandidateKind {
    /// The best sentence (`BEST_MATCH_CANDIDATE`).
    BestMatch,
    /// A phrase that starts at the lookup offset (`NORMAL_CANDIDATE_AFTER_CURSOR`).
    NormalAfterCursor,
    /// A phrase that ends at the lookup offset (`NORMAL_CANDIDATE_BEFORE_CURSOR`).
    NormalBeforeCursor,
}

impl Flavor for Pinyin {
    type CandidateKind = PinyinCandidateKind;
}

impl sealed::Sealed for Zhuyin {
    type Schemes = ZhuyinSchemes;
    const LAW: Law = Law::Zhuyin;
    const DICTIONARY_LAW: DictionaryLaw = DictionaryLaw::Zhuyin;
    // zhuyin_init, zhuyin.cpp:273.
    const DEFAULT_OPTIONS: OptionBits = OptionBits::USE_TONE.union(OptionBits::FORCE_TONE);

    fn live(options: OptionBits, schemes: &ZhuyinSchemes) -> Live {
        let defaults = PinyinSchemes::default();
        Live {
            options,
            full_scheme: schemes.full,
            double_scheme: defaults.double,
            double_fallback_cleared: defaults.double_fallback_cleared,
            zhuyin_scheme: schemes.zhuyin,
        }
    }

    fn full_scheme(schemes: &ZhuyinSchemes) -> FullPinyinScheme {
        schemes.full
    }

    fn set_full_scheme(schemes: &mut ZhuyinSchemes, scheme: FullPinyinScheme) {
        schemes.full = scheme;
    }

    fn set_zhuyin_scheme(schemes: &mut ZhuyinSchemes, scheme: ZhuyinScheme) {
        schemes.zhuyin = scheme;
    }
}

impl Flavor for Zhuyin {
    type CandidateKind = ZhuyinCandidateKind;
}
