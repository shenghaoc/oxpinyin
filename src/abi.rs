//! This module serves the oxpinyin C crates and is not public API.

pub use crate::data::table_conf_load_failed;
pub use crate::engine::{BEFORE_CURSOR_ANCHOR, Law, RowText};
pub use crate::facade::context::{LiveOptions, LiveOptionsInner};
pub use crate::facade::cursor::{AbiItem, CursorFault, KeyAt};
pub use crate::facade::instance::{
    PublishedRow, TrainingRefusal, guess_result, refuse_lookup_gram, training_answer,
};
pub use crate::input::filename;
pub use crate::marshal::{
    SentencePhrase, direct_zhuyin_reading, parser_prefix, phrase_text_bytes, phrase_text_len,
    prefix_text, scalar_text, utf8_to_ucs4,
};
