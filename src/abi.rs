//! This module serves the oxpinyin C crates and is not public API.

pub use crate::dictionary::data::table_conf_load_failed;
pub use crate::dictionary::io::filename;
pub use crate::editor::cursor::{AbiItem, CursorFault};
pub use crate::editor::engine::{BEFORE_CURSOR_ANCHOR, RowText};
pub use crate::editor::instance::{
    PublishedRow, TrainingRefusal, guess_result, refuse_lookup_gram, training_answer,
};
pub use crate::marshal::{
    SentencePhrase, direct_zhuyin_reading, parser_prefix, phrase_text_bytes, phrase_text_len,
    prefix_text, scalar_text, utf8_to_ucs4,
};
