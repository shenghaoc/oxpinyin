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

pub(crate) mod choose;
pub(crate) mod context;
pub(crate) mod cursor;
pub(crate) mod engine;
pub(crate) mod instance;
pub(crate) mod lookup;
pub(crate) mod offsets;
pub(crate) mod options;
pub(crate) mod parse;
pub(crate) mod predict;
pub(crate) mod remember;
pub(crate) mod runtime;
#[cfg(test)]
use crate::dictionary::user::test_child;
#[cfg(test)]
pub(crate) mod test_fixture;
#[cfg(test)]
mod tests;

pub use context::{
    ContextCore, LibraryLoadFault, LibraryRowAssert, MaskOutOutcome, OpenFailure, SaveOutcome,
    null_chunk_asserts,
};
pub use engine::{CharacterOffset, Selection, SessionState};
pub use instance::{InstanceCore, InstanceMut, InstanceRead, InstanceState, InstanceView};
pub use lookup::CandidateLookup;
pub use options::OptionBits;
pub use parse::{ChewingCorrections, PinyinCorrections, full_scheme, zhuyin_scheme};
pub use predict::{PredictedRow, PredictedSource, PredictionFault};
pub use runtime::{OpenError, TokenPronunciation};

// pinyin_init, pinyin.cpp:329.
/// Initial pinyin options. Tone input is enabled and incomplete input is disabled.
pub const PINYIN_DEFAULT_OPTION_WORD: OptionBits = OptionBits::USE_TONE;

// zhuyin_init, zhuyin.cpp:273.
/// Initial Zhuyin options. Tone input and forced tone are enabled and incomplete input is
/// disabled.
pub const ZHUYIN_DEFAULT_OPTION_WORD: OptionBits =
    OptionBits::USE_TONE.union(OptionBits::FORCE_TONE);
