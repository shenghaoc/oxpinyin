//! The correction choices of the batch parsers and the scheme values of the C headers.

use crate::input::OptionBits;
#[cfg(test)]
use crate::input::parser::DoublePinyinScheme;

/// How the facade forwards the option word for one-key and batch chewing parses.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ChewingCorrections {
    /// Pinyin clears `ZHUYIN_CORRECT_ALL` (`pinyin.cpp:1573,1589`).
    Masked,
    /// Zhuyin forwards the full option word (`zhuyin.cpp:1049-1054,1061-1070`).
    FromOptions,
}

impl ChewingCorrections {
    pub(crate) fn apply(self, options: OptionBits) -> OptionBits {
        match self {
            Self::Masked => options - OptionBits::ZHUYIN_CORRECT_ALL,
            Self::FromOptions => options,
        }
    }
}

/// Which correction bits the one-key full-pinyin probe reads.
///
/// Both facades run the same `parse_full_pinyin` probe on the live
/// option word; the one difference is the `PINYIN_CORRECT_ALL` mask,
/// which the libzhuyin facade applies (`zhuyin.cpp:1013` at the pin)
/// and the pinyin facade does not (`pinyin.cpp:1484`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PinyinCorrections {
    /// The pinyin facade's law: the probe reads the live option word
    /// unchanged.
    FromOptions,
    /// The libzhuyin facade's law: the probe reads the live option word
    /// minus `PINYIN_CORRECT_ALL`.
    Masked,
}

/// The double-pinyin-scheme dispatch over the header discriminants. The
/// setter validates with `DoublePinyinScheme::try_from` itself, so only the
/// tests read this.
#[cfg(test)]
#[must_use]
pub(crate) fn double_scheme(value: i32) -> Option<DoublePinyinScheme> {
    DoublePinyinScheme::try_from(value)
        .ok()
        .filter(|scheme| *scheme != DoublePinyinScheme::Customized)
}

#[cfg(test)]
mod tests;
