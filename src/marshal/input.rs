//! Phrase text from the bytes of a C string.

use crate::dictionary::vocab::PhraseText;

impl PhraseText {
    /// The phrase text of `bytes`, as GLib's `g_utf8_to_ucs4` converts them: UTF-8, and
    /// also the historical encodings of words that are not Unicode scalar values
    /// (surrogates, values above U+10FFFF, and the five- and six-byte forms). Such a
    /// word is kept as the value that the phrase table stores.
    ///
    /// Returns `None` for bytes that the conversion rejects: an overlong, truncated or
    /// otherwise malformed sequence. Empty bytes give an empty phrase.
    #[must_use]
    pub fn from_text_bytes(bytes: &[u8]) -> Option<Self> {
        if let Ok(text) = core::str::from_utf8(bytes) {
            return Some(Self::from(text));
        }
        Self::from_words(crate::marshal::decode(bytes).ok()?)
    }
}
