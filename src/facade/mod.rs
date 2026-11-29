//! The Rust layer of the libpinyin and libzhuyin C libraries.
//!
//! `oxpinyin-capi` and `oxzhuyin-capi` build on these context, instance, candidate and
//! cursor operations. Both follow the same libpinyin pin. Each C crate chooses its own
//! option forwarding, cursor behaviour and profile-marker policy, and owns the ABI handle
//! types and pointer marshalling. The
//! [architecture](https://github.com/shenghaoc/oxpinyin/blob/main/docs/architecture.md#facades)
//! describes the layering.
//!
//! Starting a parse clears the stored parse mode and original keys. Constraints and
//! sentence rows have their own lifetimes.
//!
//! ## Aborts
//!
//! Malformed or corrupt stored data and failed backend operations can abort the process,
//! as in libpinyin. Individual items omit these aborts. Their `Aborts` sections describe
//! termination caused by caller arguments or call order, or by an operation that exits
//! the process. The
//! [compatibility policy](https://github.com/shenghaoc/oxpinyin/blob/main/docs/findings/compatibility-policy.md#failure-behaviour)
//! sets this failure behaviour.

// Constitution §4: keep these non-test denials. A permitted site needs the
// narrowest justified #[expect], citing the pin's abort site or an invariant
// making failure unreachable; see docs/rust-conventions.md.
// An expectation proves lint coverage, not correspondence with the pin.
// Inline #[cfg(test)] modules are exempt; tests/, benches/ and examples/
// are separate crates.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]
#![cfg_attr(not(test), deny(clippy::expect_used))]
#![cfg_attr(not(test), deny(clippy::panic))]
#![cfg_attr(not(test), deny(clippy::panic_in_result_fn))]
#![cfg_attr(not(test), deny(clippy::unreachable))]
#![warn(missing_docs)]

pub(crate) mod aux_text;
pub(crate) mod choose;
pub(crate) mod context;
pub(crate) mod cursor;
pub(crate) mod export_rows;
pub(crate) mod import;
pub(crate) mod instance;
pub(crate) mod lookup;
pub(crate) mod offsets;
pub(crate) mod parse;
pub(crate) mod predict;
pub(crate) mod remember;
pub(crate) mod snapshot;
#[cfg(test)]
use crate::user::test_child;
#[cfg(test)]
mod test_fixture;
#[cfg(test)]
mod tests;

pub use aux_text::AuxText;
pub use context::{
    ContextCore, LibraryLoadFault, LibraryRowAssert, MaskOutOutcome, OpenFailure, SaveOutcome,
    null_chunk_asserts,
};
pub use export_rows::{
    BigramExportWalk, BigramProbeFault, BigramStep, ExportAssert, ExportRow, ExportStep,
    ExportedBigramRow, GramLoadFault, PhraseExportCursor,
};
pub use import::ImportError;
pub use instance::{InstanceCore, InstanceMut, InstanceRead, InstanceState, InstanceView};
pub use lookup::CandidateLookup;
pub use parse::{ChewingCorrections, PinyinCorrections, full_scheme, zhuyin_scheme};
pub use predict::{PredictedRow, PredictedSource, PredictionFault};
pub use snapshot::{CandidateSnapshot, SnapshotRow, TextSpan};

// The items of the modules below that are part of the library's interface. The C crates
// import them from here.
pub use crate::data::{TableConf, TableConfSite};
pub use crate::engine::{
    Candidate, CandidateKind, CandidateList, CharacterOffset, EngineError, Selection, SessionState,
};
pub use crate::model::TokenPhrase;
pub use crate::parser::{ChewingKey, DoublePinyinScheme, FullPinyinScheme, KeyText, ZhuyinScheme};
pub use crate::runtime::{OpenError, TokenPronunciation};
pub use crate::ucs4::OutwardWords;
pub use crate::user::library_loop::LibraryLoopStop;
pub use crate::user::replay::JournalFault;
pub use crate::user::{UserConfLaw, UserStoreError, is_user_token};
pub use crate::vocab::{
    ADDON_DICTIONARY, GBK_DICTIONARY, MAX_PHRASE_LENGTH, NETWORK_DICTIONARY, NULL_TOKEN,
    PHRASE_INDEX_LIBRARY_COUNT, PHRASE_INDEX_LIBRARY_MASK, PHRASE_MASK, PhraseText, PhraseToken,
    SyllableKey, TSI_DICTIONARY, USER_DICTIONARY, phrase_index_make_token,
};

// pinyin_init, pinyin.cpp:329.
/// Initial pinyin options. Tone input is enabled and incomplete input is disabled.
pub const PINYIN_DEFAULT_OPTION_WORD: crate::OptionBits = crate::OptionBits::USE_TONE;

// zhuyin_init, zhuyin.cpp:273.
/// Initial Zhuyin options. Tone input and forced tone are enabled and incomplete input is
/// disabled.
pub const ZHUYIN_DEFAULT_OPTION_WORD: crate::OptionBits =
    crate::OptionBits::USE_TONE.union(crate::OptionBits::FORCE_TONE);
