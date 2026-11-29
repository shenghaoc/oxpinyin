//! Unsupported interfaces for this workspace's command-line tools and tests.
//! These interfaces may change without notice.

pub use crate::conversion::nbest::nbest_sentences_generation;
pub use crate::conversion::phrase::phrase_segment_ucs4;
pub use crate::dictionary::data::chewing_table::{
    ChewingTable, DefaultDbm, RawChewingDbm, visit_matching_items,
};
pub use crate::dictionary::data::phrase_library::backing::LibraryBytes;
pub use crate::dictionary::data::phrase_table::PhraseTable;
pub use crate::dictionary::io::chunk::read::{ChunkLoadError, load as load_chunk};
pub use crate::dictionary::io::native::{c_stderr, fopen};
#[cfg(windows)]
pub use crate::dictionary::io::native::{errno_location, wide_path};
pub use crate::dictionary::io::path::build_path;
pub use crate::dictionary::single_gram::layout::is_complete;
pub use crate::dictionary::user::persistence::journal_item_bytes;
pub use crate::dictionary::user::replay::ReplayedLibrary;
pub use crate::dictionary::vocab::fuzzy::{fuzzy_chewing_finals, fuzzy_chewing_initials};
pub use crate::editor::engine::session::{apostrophe_extended, build_scan_matrix_over};
pub use crate::input::direct::parse as scan_direct;
pub use crate::input::matrix::{ParsedMatrix, ScanMatrix};
pub use crate::input::scheme::parse_zhuyin_direct_key;

// The items of each module that the tools, the fuzz targets and the test fixtures
// name, under the owning module's own path.
pub mod data {
    pub use crate::dictionary::data::{
        BigramTable, BigramTables, DEFAULT_STORE_DB_FORMAT, DictError, FileName, FileType,
        LibrarySet, PhoneticType, PhraseLibraries, SystemTables, TableConf, TableError, TableRow,
        chewing_index_key,
    };
    pub mod chunk_format {
        pub use crate::dictionary::data::chunk_format::{
            CHUNK_HEADER_SIZE, build_memory_chunk, chunk_checksum,
        };
    }
    pub mod phrase_library {
        pub use crate::dictionary::data::phrase_library::{
            ChunkItem, FIRST_ITEM_OFFSET, INDEX_ONE, LibraryError, PhraseItemView, PhraseLibrary,
            SEPARATOR, build_chunk,
        };
    }
    pub mod row_format {
        pub use crate::dictionary::data::row_format::encode_token_key;
        pub mod phrase_index {
            pub use crate::dictionary::data::row_format::phrase_index::{
                decode_tokens, encode_ucs4_key_scalars,
            };
        }
        pub mod pinyin_index {
            pub use crate::dictionary::data::row_format::pinyin_index::{
                PinyinIndexItem, decode_items, encode_complete_key, encode_incomplete_key,
                encode_item,
            };
        }
        pub mod punct {
            pub use crate::dictionary::data::row_format::punct::decode_puncts;
        }
    }
    pub mod user_files {
        pub use crate::dictionary::data::user_files::{
            SystemVersions, UserDbm, UserFileLayout, UserTableInfo,
        };
    }
}
pub mod engine {
    pub use crate::editor::engine::{Law, NbestShape};
}
pub mod graph {
    pub use crate::input::graph::{Edge, SegmentGraph};
}
pub mod input {
    pub use crate::dictionary::io::{FileName, path_from_bytes, path_to_bytes};
    pub use crate::input::syllable_key::SyllableKey;
    pub mod chunk {
        pub use crate::dictionary::io::chunk::save;
    }
}
pub mod model {
    pub use crate::dictionary::model::{Dictionary, LanguageModel, PhraseList};
}
pub mod parser {
    pub use crate::input::parser::{
        Completeness, DoublePinyinParser, FullPinyinParser, ZhuyinParser, parse_zhuyin_direct,
    };
}
pub mod single_gram {
    pub use crate::dictionary::single_gram::{
        SingleGramRecord, checked_get_freq, encode_single_gram, get_total_freq, retrieve_all,
    };
}
pub mod store {
    pub use crate::dictionary::store::{
        AccessMode, BackendError, DbmKind, DefaultStore, DefaultUserBigramDb, RawReadStore,
        StoreError, SystemAttachment, UserBigramDb, WriteStore,
    };
}
pub mod user {
    pub use crate::dictionary::user::{
        CEILING_SEED, DictionaryLaw, INITIAL_SEED, LibraryLoopRows, PinyinKey, SystemLibrary,
        SystemOriginals, UserStore, UserStoreError, add_system_reading,
    };
}
pub mod vocab {
    pub use crate::dictionary::vocab::{PhraseEntry, SENTENCE_START, phrase_index_library_index};
}

/// File extension for [`crate::dictionary::store::DefaultStore`]'s native tables: the
/// `FILE_EXTENSION` of the backend that the build selects.
pub const DEFAULT_STORE_EXT: &str = crate::dictionary::store::DefaultStore::FILE_EXTENSION;

/// The key of a canonical pinyin spelling, tone zero, for the tools and the test
/// fixtures that build stored keys from their spelling.
#[must_use]
pub fn chewing_key_from_pinyin(text: &str) -> Option<crate::input::ChewingKey> {
    crate::input::ChewingKey::from_pinyin(text)
}

/// The code points of `text` before the first zero, in either representation, for the
/// tools that read a phrase as UCS-4 words.
#[must_use]
pub fn outward_words(text: &crate::dictionary::PhraseText) -> reachable::OutwardWords<'_> {
    text.outward_words()
}

/// The sentence phrase of an item's stored words. For the C crates' tests of the sentence
/// chain, the one witness of a phrase that GLib does not convert: a word at or above
/// `0x8000_0000` before the first zero.
#[must_use]
pub fn sentence_phrase_from_words(
    words: impl IntoIterator<Item = u32>,
) -> crate::editor::SentencePhrase {
    crate::editor::SentencePhrase::from_words(words.into_iter().collect())
}

/// The sentence phrase of a text with no item behind it. For the same tests.
#[must_use]
pub fn sentence_phrase_from_text(
    text: crate::dictionary::PhraseText,
) -> crate::editor::SentencePhrase {
    crate::editor::SentencePhrase::from_text(text)
}

/// The ordinary NUL-free text of `text`, or `None` for stored words, for the tools that
/// print a phrase.
#[must_use]
pub fn phrase_text_as_str(text: &crate::dictionary::PhraseText) -> Option<&str> {
    text.as_str()
}

/// Whether the pin's training of row `index` terminates at one of its asserts
/// ([`crate::editor::Session`]'s training walk, without training). Reads only. For the C
/// crate's fuzz probe.
#[cfg(fuzzing)]
#[must_use]
pub fn train_aborts<F: crate::editor::Flavor>(
    session: &crate::editor::Session<'_, F>,
    index: u8,
) -> bool {
    session.train_aborts(index)
}

/// Whether the pin's NBEST choose of row `rank` asserts: a missing result, or a differing
/// phrase whose constraint write answers zero. Reads only. For the C crate's fuzz probe.
#[cfg(fuzzing)]
#[must_use]
pub fn nbest_choose_aborts<F: crate::editor::Flavor>(
    session: &crate::editor::Session<'_, F>,
    rank: u8,
) -> bool {
    session.nbest_choose_aborts(rank)
}

/// Whether the last guess sorted without the sentence candidate
/// (`SORT_WITHOUT_SENTENCE_CANDIDATE`, `pinyin.h:56`). For the C crate's fuzz probe.
#[cfg(fuzzing)]
#[must_use]
pub fn sorts_without_sentence_candidate<F: crate::editor::Flavor>(
    session: &crate::editor::Session<'_, F>,
) -> bool {
    session.sorts_without_sentence_candidate()
}

/// Whether an import of `phrase` with the full-pinyin reading `pinyin` into library
/// `index` panics at one of the pin's asserts. Reads only. For the C crate's fuzz probe,
/// which skips such a call.
#[cfg(fuzzing)]
#[must_use]
pub fn import_pinyin_asserts(
    context: &crate::editor::Context<crate::editor::Pinyin>,
    index: u8,
    phrase: crate::dictionary::PhraseText,
    pinyin: &[u8],
) -> bool {
    context.import_pinyin_asserts(index, phrase, pinyin)
}

/// Whether the user data of `context` changed since the last save: the pin's
/// `m_modified` (`pinyin.cpp:1137`). A save answers
/// [`crate::editor::SaveError::NotModified`] while this is false. For the C crates' tests,
/// the one witness that reads it without a save.
#[must_use]
pub fn is_modified<F: crate::editor::Flavor>(context: &crate::editor::Context<F>) -> bool {
    context.runtime.user_store().is_modified()
}

/// The total of the unigram frequencies of the loaded libraries of `context`, with its
/// changes: the pin's `get_phrase_index_total_freq`, wrapped at `guint32`. For the C
/// crates' tests: the C ABI gives the frequency of a token, but not this divisor.
#[must_use]
pub fn unigram_total<F: crate::editor::Flavor>(context: &crate::editor::Context<F>) -> u64 {
    context.runtime.lm().amplified_total()
}

/// Types that the interfaces above return or accept.
pub mod reachable {
    pub use crate::conversion::constraint::{ConstraintStore, PhraseSpan};
    pub use crate::conversion::error::EngineError;
    pub use crate::conversion::nbest::NbestRow;
    pub use crate::dictionary::data::dict::SystemDictionary;
    pub use crate::dictionary::data::lm::{BigramLanguageModel, LmError};
    pub use crate::dictionary::data::phrase_library::LayoutFault;
    pub use crate::dictionary::data::user_files::UserConfError;
    pub use crate::dictionary::io::chunk::read::LoadedChunk;
    pub use crate::dictionary::model::{
        MergedGram, NbestStepCosts, NbestStepRow, NbestSuccessors, NbestTokenCosts,
        PhraseIndexRanges, TokenPhrase, TrellisItem, TrellisPathMemo, UnreadableRows,
    };
    pub use crate::dictionary::phrase_item::PronunciationView;
    pub use crate::dictionary::single_gram::GramFault;
    #[cfg(feature = "bdb")]
    pub use crate::dictionary::store::bdb::{BdbStore, BdbUserBigramDb};
    #[cfg(feature = "kyotocabinet")]
    pub use crate::dictionary::store::kyotocabinet::{KcStore, KcUserBigramDb};
    #[cfg(feature = "tkrzw")]
    pub use crate::dictionary::store::tkrzw::{TkrzwStore, TkrzwUserBigramDb};
    pub use crate::dictionary::ucs4::OutwardWords;
    pub use crate::dictionary::user::library_table::{IntoIter, Iter, IterMut, LibraryTable};
    pub use crate::dictionary::user::live_system::{LiveSystemItems, Lookup, SystemItem};
    pub use crate::dictionary::user::lookup::UserLookup;
    pub use crate::dictionary::user::persistence::ProfileCheck;
    pub use crate::dictionary::user::phrase::{UserPhrase, UserPronunciation};
    pub use crate::editor::runtime::PathPricing;
    pub use crate::input::matrix::ScanKey;
    pub use crate::input::scheme::{DoublePinyinKey, DoublePinyinParse, ZhuyinKey, ZhuyinParse};
}
