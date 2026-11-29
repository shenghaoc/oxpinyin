//! The byte encodings of phrase text that GLib defines: `g_utf8_to_ucs4` in and
//! `g_ucs4_to_utf8` out. Both of the pin's glue files call GLib for them.

mod input;
mod phrase_text;
mod ucs4;

pub use phrase_text::SentencePhrase;
pub(crate) use phrase_text::{
    for_each_stored_word_bytes, phrase_text_bytes, phrase_text_len, stored_words_text_len,
};
pub(crate) use ucs4::decode;
