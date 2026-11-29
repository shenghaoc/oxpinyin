//! This module serves the oxpinyin C crates and is not public API.

pub use crate::dictionary::data::table_conf_load_failed;
pub use crate::dictionary::io::filename;
pub use crate::editor::cursor::CursorFault;
pub use crate::editor::instance::{
    TrainingRefusal, guess_result, refuse_lookup_gram, training_answer,
};
pub use crate::marshal::{
    SentencePhrase, direct_zhuyin_reading, parser_prefix, phrase_text_bytes, phrase_text_len,
    prefix_text, utf8_to_ucs4,
};
