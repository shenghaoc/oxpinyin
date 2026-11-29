//! Safe input conversion and phrase encoding for the two C facades.

mod input;
mod phrase_text;
mod ucs4;

#[cfg(any(test, feature = "unstable-abi"))]
pub use input::utf8_to_ucs4;
#[cfg(any(test, feature = "unstable-abi"))]
pub use input::{direct_zhuyin_reading, parser_prefix, scalar_text};
#[cfg(any(test, feature = "unstable-abi"))]
pub use phrase_text::SentencePhrase;
pub use phrase_text::phrase_text_bytes;
#[cfg(any(test, feature = "unstable-abi"))]
pub use phrase_text::phrase_text_len;
pub(crate) use phrase_text::{for_each_stored_word_utf8, stored_words_utf8_len};
#[cfg(any(test, feature = "unstable-abi"))]
pub(crate) use ucs4::decode;
#[cfg(any(test, feature = "unstable-abi"))]
pub use ucs4::prefix_text;
