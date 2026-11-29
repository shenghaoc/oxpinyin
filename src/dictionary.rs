//! Phrase libraries, phrase tokens and text, the user store with its import and export,
//! and the storage backends.

#[forbid(unsafe_code)]
pub(crate) mod data;
#[forbid(unsafe_code)]
pub(crate) mod export_rows;
#[forbid(unsafe_code)]
pub(crate) mod import;
pub(crate) mod io;
#[forbid(unsafe_code)]
pub(crate) mod packed_records;
#[forbid(unsafe_code)]
pub(crate) mod phrase_item;
#[forbid(unsafe_code)]
pub(crate) mod single_gram;
pub(crate) mod store;
#[forbid(unsafe_code)]
pub(crate) mod ucs4;
#[forbid(unsafe_code)]
pub(crate) mod user;
#[forbid(unsafe_code)]
pub(crate) mod vocab;

pub use data::{TableConf, TableConfSite};
pub use export_rows::{
    BigramExportWalk, BigramProbeFault, BigramStep, ExportAssert, ExportRow, ExportStep,
    ExportedBigramRow, GramLoadFault, PhraseExportCursor,
};
pub use import::ImportError;
pub use ucs4::OutwardWords;
pub use user::library_loop::LibraryLoopStop;
pub use user::replay::JournalFault;
pub use user::{UserConfLaw, UserStoreError, is_user_token};
pub use vocab::{
    ADDON_DICTIONARY, GBK_DICTIONARY, MAX_PHRASE_LENGTH, NETWORK_DICTIONARY, NULL_TOKEN,
    PHRASE_INDEX_LIBRARY_COUNT, PHRASE_INDEX_LIBRARY_MASK, PHRASE_MASK, PhraseText, PhraseToken,
    SyllableKey, TSI_DICTIONARY, USER_DICTIONARY, phrase_index_make_token,
};
