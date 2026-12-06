//! Option bits, phonetic and syllable keys, the full-pinyin, double-pinyin and zhuyin
//! parsers with their schemes, and the key matrix of a parse.

pub(crate) mod chewing_key;
pub(crate) mod chewing_key_data;
pub(crate) mod corrections;
pub(crate) mod direct;
pub(crate) mod full_pinyin_index;
pub(crate) mod graph;
pub(crate) mod matrix;
pub(crate) mod options;
pub(crate) mod parser;
pub(crate) mod position;
pub(crate) mod scheme;
pub(crate) mod string_tables {
    use super::options::table_row::{
        ZHUYIN_CORRECT_ETEN26, ZHUYIN_CORRECT_HSU, ZHUYIN_CORRECT_SHUFFLE, ZHUYIN_INCOMPLETE,
    };
    include!(concat!(env!("OUT_DIR"), "/string_tables.rs"));
}
pub(crate) mod syllable_key;
pub(crate) mod syllables;
pub(crate) mod zhuyin_map;

pub use options::OptionBits;
pub use parser::{DoublePinyinScheme, FullPinyinScheme, KeyText, PhoneticKey, ZhuyinScheme};
pub use position::{Column, InputPos};
pub use scheme::SchemeError;
