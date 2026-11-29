//! Helpers that several modules share.

pub(crate) mod stable_sort;
pub(crate) mod static_strings;
pub(crate) mod string_tables {
    use crate::editor::options::table_row::{
        ZHUYIN_CORRECT_ETEN26, ZHUYIN_CORRECT_HSU, ZHUYIN_CORRECT_SHUFFLE, ZHUYIN_INCOMPLETE,
    };
    include!(concat!(env!("OUT_DIR"), "/string_tables.rs"));
}
