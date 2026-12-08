//! User phrase libraries, learning state, and profile persistence. [`UserStore`] owns the
//! user indexes, bigram counts, and live system-item changes. The session reads these
//! through [`crate::dictionary::model::UserModel`]. [`UserStore::is_modified`] reports pending
//! changes, which the editor's context saves.
//!
//! The editor exports the phrases and the bigrams of a profile from this store.
//! [`crate::dictionary::data`] owns the on-disk codecs.

// The USER_FILE sub-indexes and user bigram supply pinyin_save. See
// docs/design/dictionary.md#the-user-store.
#![warn(missing_docs)]
// The store and the items its interface names are public for the fuzz targets alone,
// which reach them through `crate::__internal` under `--cfg fuzzing`. Without that cfg
// they are crate-internal, and `pub` is unreachable.
#![cfg_attr(
    not(fuzzing),
    expect(
        unreachable_pub,
        reason = "only the fuzz seam, gated on `fuzzing`, makes the store's items public"
    )
)]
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

pub(crate) mod phrase;
mod phrase_table;
mod seed;

pub(crate) mod library_loop;
pub(crate) mod library_table;
pub(crate) mod live_system;
pub(crate) mod lookup;
mod model;
pub(crate) mod persistence;
mod records;
pub(crate) mod replay;
mod store;
pub(crate) mod store_libpinyin;
mod system_items;
#[cfg(test)]
pub(crate) mod test_child;
#[cfg(test)]
mod test_session;
mod user_index;
mod user_library;
mod user_phrase_table;

pub(crate) use crate::dictionary::data::LibrarySet;
pub use library_loop::LibraryLoopRows;
pub(crate) use library_table::LibraryTable;
pub(crate) use live_system::{ItemOrigin, LiveSystemItems, StepLibraries, SystemItem};
pub(crate) use lookup::UserLookup;

pub use persistence::{DictionaryLaw, SystemLibrary, SystemOriginals};
pub(crate) use persistence::{MaskLogs, ProfileCheck, SaveBaseline, system_originals};
#[cfg(test)]
pub(crate) use phrase::FIRST_USER_TOKEN;
#[cfg(test)]
pub(crate) use phrase::key_syllable;
pub(crate) use phrase::{
    ADD_PHRASE_UNIGRAM_FACTOR, DEFAULT_PHRASE_COUNT, UserPhrase, UserPronunciation,
};
pub(crate) use phrase::{MAX_KEY_TONE, toned_key};
pub use phrase::{PinyinKey, is_user_token};
pub(crate) use replay::UnigramAdd;
pub use store::{UserStore, UserStoreError, add_system_reading};
#[cfg(test)]
pub(crate) use test_session::UserState;

#[cfg(test)]
#[path = "../../../tests/support/native_fixture.rs"]
pub(crate) mod native_fixture;

#[cfg(all(test, feature = "tkrzw"))]
#[path = "../../../tests/common/contract_data.rs"]
pub(crate) mod contract_data;

pub(crate) use persistence::{PersistenceError, SystemLibraryRef, check_format_unnamed, fini};
#[cfg(fuzzing)]
pub use seed::CEILING_SEED;
pub use seed::INITIAL_SEED;
pub(crate) use seed::unigram_delta;

pub(crate) use phrase_table::key_ucs4 as phrase_key_ucs4;

#[cfg(any(test, fuzzing))]
pub(crate) use persistence::load_session_in_loop;
pub(crate) use persistence::{
    LiveSubIndex, LoadedPinyinIndex, LoadedProfile, MaskStop, SaveRemapFault, SaveReporting,
    SaveSource, SessionProfile, check_format, load_library_logs_live, load_masked_logs_live,
    load_user_bigram_db, load_user_library, read_mask_log, read_save_baseline, record_skip,
    save_reporting,
};

#[cfg(test)]
pub(crate) use persistence::{chewing_rows, encode_live_diff};
pub(crate) use phrase::add_phrase_token;

#[cfg(test)]
pub(crate) use store::tests::seed_bigram;

// Re-exports that only the tests of other modules name.
#[cfg(test)]
pub(crate) use live_system::Lookup;
#[cfg(test)]
pub(crate) use persistence::Loaded;
#[cfg(test)]
pub(crate) use phrase::KEY_SYLLABLE_MASK;
