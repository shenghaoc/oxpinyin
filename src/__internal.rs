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
pub use crate::editor::context::null_chunk_asserts;
pub use crate::editor::engine::session::{apostrophe_extended, build_scan_matrix_over};
pub use crate::input::direct::parse as scan_direct;
pub use crate::input::matrix::{ParsedMatrix, ScanMatrix};
pub use crate::input::scheme::parse_zhuyin_direct_key;

// The items of each module that the tools, the fuzz targets and the test fixtures
// name, under the owning module's own path.
pub mod data {
    pub use crate::dictionary::data::{
        BigramTable, BigramTables, DEFAULT_STORE_DB_FORMAT, DictError, FileName, FileType,
        LibrarySet, PhoneticType, PhraseLibraries, PunctTable, SystemTables, TableConfError,
        TableError, TableRow, chewing_index_key,
    };
    pub mod chunk_format {
        pub use crate::dictionary::data::chunk_format::{
            CHUNK_HEADER_SIZE, build_memory_chunk, chunk_checksum,
        };
    }
    pub mod phrase_library {
        pub use crate::dictionary::data::phrase_library::{
            ChunkItem, FIRST_ITEM_OFFSET, INDEX_ONE, LibraryError, PhraseItemView, PhraseLibrary,
            RowFault, SEPARATOR, build_chunk, directory_reads_as_a_chunk,
        };
    }
    pub mod row_format {
        pub use crate::dictionary::data::row_format::encode_token_key;
        pub mod phrase_index {
            pub use crate::dictionary::data::row_format::phrase_index::{
                decode_tokens, encode_ucs4_key, encode_ucs4_key_scalars,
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
    pub use crate::editor::engine::{Law, NbestShape, Session, SessionState};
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
        CEILING_SEED, DictionaryLaw, INITIAL_SEED, KEY_TONE_SHIFT, LibraryLoopRows, MAX_KEY_TONE,
        PinyinKey, SystemLibrary, SystemOriginals, UserStore, add_system_reading,
        key_pinyin_string, toned_key,
    };
}
pub mod runtime {
    pub use crate::editor::runtime::{Runtime, RuntimeDict, RuntimeLm};
}
pub mod vocab {
    pub use crate::dictionary::vocab::{PhraseEntry, SENTENCE_START, phrase_index_library_index};
}

/// File extension for [`crate::dictionary::store::DefaultStore`]'s native tables — one per peer;
/// the store forces its database type through open parameters, so the
/// extension is naming, not detection.
#[cfg(feature = "kyotocabinet")]
pub const DEFAULT_STORE_EXT: &str = "kct";
/// File extension for [`crate::dictionary::store::DefaultStore`]'s native tables (tkrzw `TreeDBM`).
#[cfg(feature = "tkrzw")]
pub const DEFAULT_STORE_EXT: &str = "tkt";
/// File extension for [`crate::dictionary::store::DefaultStore`]'s native tables (Berkeley DB).
/// The DBM files libpinyin itself uses carry its own names
/// (`bigram.db`, `pinyin_index.bin`, …); this extension names this
/// backend's session-scratch containers and the `fixtures/w3`
/// directory of this backend.
#[cfg(feature = "bdb")]
pub const DEFAULT_STORE_EXT: &str = "db";

/// The key of a canonical pinyin spelling, tone zero, for the tools and the test
/// fixtures that build stored keys from their spelling.
#[must_use]
pub fn chewing_key_from_pinyin(text: &str) -> Option<crate::input::ChewingKey> {
    crate::input::ChewingKey::from_pinyin(text)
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
    pinyin: &str,
) -> bool {
    context.import_pinyin_asserts(index, phrase, pinyin)
}

/// The newline a native text-mode `fopen("w")` writes: CRLF on Windows,
/// LF on Unix. The pin's `user.conf` and generated text tables inherit it.
pub const TEXT_NEWLINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// The storage that the C crates' own tests read behind the context and the session.
pub mod readers {
    use crate::dictionary::user::UserStore;
    use crate::editor::flavor::Flavor;
    use crate::editor::runtime::{Runtime, RuntimeDict, RuntimeLm};
    use crate::editor::{Context, Session};

    /// The storage readers of one instance operation.
    pub trait InstanceViewReaders {
        /// The current dictionary reader.
        fn dict(&self) -> RuntimeDict<'_>;
        /// The learning store borrowed for this operation.
        fn user(&self) -> &UserStore;
        /// The current language-model reader.
        fn lm(&self) -> RuntimeLm<'_>;
    }

    impl<F: Flavor> InstanceViewReaders for Session<'_, F> {
        fn dict(&self) -> RuntimeDict<'_> {
            self.context.runtime.dict()
        }

        fn user(&self) -> &UserStore {
            self.context.runtime.user_store()
        }

        fn lm(&self) -> RuntimeLm<'_> {
            self.context.runtime.lm()
        }
    }

    /// The storage owners of one context.
    pub trait ContextCoreStorage {
        /// The context's user store.
        fn user_store(&self) -> &UserStore;
        /// The context's user store, for a change.
        fn user_store_mut(&mut self) -> &mut UserStore;
        /// The shared assembly, for a change.
        fn runtime_mut(&mut self) -> &mut Runtime;
    }

    impl<F: Flavor> ContextCoreStorage for Context<F> {
        fn user_store(&self) -> &UserStore {
            self.runtime.user_store()
        }

        fn user_store_mut(&mut self) -> &mut UserStore {
            self.runtime.user_store_mut()
        }

        fn runtime_mut(&mut self) -> &mut Runtime {
            &mut self.runtime
        }
    }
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
    pub use crate::dictionary::user::library_table::{IntoIter, Iter, IterMut, LibraryTable};
    pub use crate::dictionary::user::live_system::{LiveSystemItems, Lookup, SystemItem};
    pub use crate::dictionary::user::lookup::UserLookup;
    pub use crate::dictionary::user::persistence::ProfileCheck;
    pub use crate::dictionary::user::phrase::{UserPhrase, UserPronunciation};
    pub use crate::editor::runtime::PathPricing;
    pub use crate::input::matrix::ScanKey;
    pub use crate::input::scheme::{DoublePinyinKey, DoublePinyinParse, ZhuyinKey, ZhuyinParse};
}
