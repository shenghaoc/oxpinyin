//! Contexts, instances and their operations: the Rust layer under the libpinyin and
//! libzhuyin C libraries.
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
//! ## Panics and aborts
//!
//! An operation panics where libpinyin asserts and aborts the process where libpinyin
//! calls `abort()`, as the
//! [compatibility policy](https://github.com/shenghaoc/oxpinyin/blob/main/docs/findings/compatibility-policy.md#failure-behaviour)
//! sets. Each item lists these endings under `# Panics` and `# Aborts`. Their conditions
//! fall into three families:
//!
//! - **Arguments and state in the process.** The caller's arguments, the composition of
//!   the instance or the tables of the context decide the ending. Each such condition
//!   names its check: an argument test, or a method that reads the state before the
//!   call, such as [`Session::has_nbest_rank`], [`Session::column_keys`] or
//!   [`Context::unigram_total`]. A caller that makes the check does not meet the ending.
//! - **Input and output inside the call.** A file or database operation fails while the
//!   call runs. Nothing before the call can tell that the operation will fail.
//! - **Corrupt stored data.** A file or a database record that the call reads is in a
//!   form that libpinyin's own writers do not produce: a gram shorter than its total, a
//!   library header that does not read, a `table.conf` or `user.conf` token outside the
//!   formats.
//!
//! A condition of the last two families takes one of two shapes. Either it ends the call
//! where it ends libpinyin's call, or the library reports it and the call goes on or
//! returns `Err`. The library reports a condition where libpinyin itself goes on, as for
//! a saved file that does not rename ([`Event::RenameFailed`]), and where libpinyin's
//! ending is a crash that the
//! [divergence register](https://github.com/shenghaoc/oxpinyin/blob/main/docs/findings/upstream-divergences.md)
//! records, as for a phrase library that does not map ([`Event::MapFailed`]) or an addon
//! row that names no chunk ([`AddonLoadError::NullChunk`]). An item's own sections are the
//! authority on which shape each of its conditions takes.
//!
//! The last two families are part of the contract. The library has no check of stored
//! data or of the file system ahead of a call: it reads them as libpinyin does. This note
//! promises no more of them than that. An item lists the conditions of these families
//! that it knows of and names no check for them; a condition it does not list has no
//! check either.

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
pub(crate) mod candidates;
pub(crate) mod choose;
pub(crate) mod context;
pub(crate) mod cursor;
pub(crate) mod engine;
pub(crate) mod error;
pub(crate) mod export_rows;
pub(crate) mod flavor;
pub(crate) mod import;
pub(crate) mod instance;
pub(crate) mod lookup;
pub(crate) mod offsets;
pub(crate) mod parse;
pub(crate) mod predict;
pub(crate) mod publish;
pub(crate) mod remember;
pub(crate) mod runtime;
pub(crate) mod session;
pub(crate) mod sort_options;
#[cfg(test)]
use crate::dictionary::user::test_child;
#[cfg(test)]
pub(crate) mod test_fixture;
#[cfg(test)]
mod tests;

pub use crate::marshal::SentencePhrase;
pub use candidates::{Candidate, CandidateKey, CandidateRewrite, Candidates};
pub use choose::{PinyinChoice, PinyinChosen, ZhuyinChoice};
pub use context::{AddUnigramError, AddonLoadError, Context, Event, MaskOutError, SaveError};
pub use cursor::KeySpan;
pub use error::{
    CandidatesError, CharacterOffsetError, ChooseError, ChoosePredictedError, GuessError,
    ParseError, RememberError, RemoveError, SegmentError, TrainError,
};
pub use export_rows::{
    BigramExportError, BigramExportWalk, BigramStep, ExportRow, ExportedBigramRow,
    PhraseExportCursor,
};
pub use flavor::{
    Flavor, Pinyin, PinyinCandidateKind, PinyinInputMode, Zhuyin, ZhuyinCandidateKind,
    ZhuyinInputMode,
};
pub use import::ImportError;
pub use instance::Instance;
pub use predict::PredictError;
pub use runtime::{OpenError, TokenPhraseInfo, TokenPronunciation};
pub use session::Session;
pub use sort_options::SortOptions;

#[cfg(test)]
pub(crate) const PINYIN_DEFAULT_OPTION_WORD: crate::input::OptionBits =
    <Pinyin as flavor::sealed::Sealed>::DEFAULT_OPTIONS;
#[cfg(test)]
pub(crate) const ZHUYIN_DEFAULT_OPTION_WORD: crate::input::OptionBits =
    <Zhuyin as flavor::sealed::Sealed>::DEFAULT_OPTIONS;
