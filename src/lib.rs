//! oxpinyin is an idiomatic Rust rewrite of libpinyin. It aims for close to bug-for-bug
//! compatibility with the pinned upstream release.
//!
//! The crate's Rust API is a supported product, not a facade over the C APIs. It is
//! pre-1.0: a 0.x minor release can make breaking changes. `oxpinyin-capi` provides
//! `libpinyin` and `oxzhuyin-capi` provides `libzhuyin` on top of the same API. Three
//! modules make it up: [`editor`] (contexts, instances and their operations), [`input`]
//! (keys, parsers and schemes) and [`dictionary`] (phrase tokens and texts).
//!
//! ## Quick start
//!
//! A [`Context`](editor::Context) holds the system data and the user profile of one
//! library, [`Pinyin`](editor::Pinyin) or [`Zhuyin`](editor::Zhuyin). An
//! [`Instance`](editor::Instance) holds one composition, and
//! [`Context::session`](editor::Context::session) borrows both for each operation:
//!
//! ```rust,ignore
//! use oxpinyin::editor::{Context, Event, Instance, Pinyin, PinyinCandidateKind, PinyinInputMode, SortOptions};
//! use oxpinyin::input::Column;
//!
//! let mut events = |event: Event<'_>| eprintln!("{event:?}");
//! let mut context = Context::<Pinyin>::open(system_dir, Some(user_dir), &mut events)?;
//! let mut instance = Instance::<Pinyin>::default();
//! let mut session = context.session(&mut instance);
//! session.parse(PinyinInputMode::FullPinyin, b"nihao")?;
//! session.guess_candidates(Column::new(0), SortOptions::BY_PHRASE_LENGTH | SortOptions::BY_FREQUENCY)?;
//! let first = session.candidates().first().map(|row| (row.key(), row.kind()));
//! if let Some((key, kind)) = first
//!     && (kind != PinyinCandidateKind::NbestMatch || session.can_choose_nbest(key.nbest_index))
//! {
//!     session.choose_candidate(Column::new(0), key, kind).choice?;
//!     session.guess_sentence()?;
//!     if session.can_train(0) {
//!         session.train(0)?;
//!     }
//! }
//! match context.save_user(&mut events) {
//!     Ok(()) | Err(oxpinyin::editor::SaveError::NotModified) => {}
//!     Err(error) => return Err(error.into()),
//! }
//! ```
//!
//! An operation panics where libpinyin asserts and aborts where libpinyin aborts. The
//! [editor module](editor#panics-and-aborts) sorts these endings into families. Each
//! method lists its own under `# Panics` and `# Aborts`, with the check that rules out
//! those its arguments and state decide, as
//! [`Session::can_choose_nbest`](editor::Session::can_choose_nbest) and
//! [`Session::can_train`](editor::Session::can_train) do above.
//!
//! The `pinyin_session` example in the repository runs this flow on a data directory
//! given on its command line.
//!
//! ## Storage backend
//!
//! Exactly one storage backend feature must be enabled: `tkrzw` (the default),
//! `kyotocabinet` or `bdb`. The build fails with none or with more than one, so
//! `--all-features` is not supported. A system data directory names the backend that
//! wrote it in the `database format:` line of its `table.conf`.
//!
//! ## Further reading
//!
//! - [Supported external interfaces](https://github.com/shenghaoc/oxpinyin/blob/main/docs/constitution.md#external-interfaces)
//! - [Backend selection](https://github.com/shenghaoc/oxpinyin/blob/main/docs/architecture.md#backend-selection)
//! - [Upstream pin](https://github.com/shenghaoc/oxpinyin/blob/main/tools/oracle/oracle-pin.txt)
#![deny(unsafe_code)]
#![warn(missing_docs)]
#![warn(unreachable_pub)]
// Constitution §4: keep these non-test denials. A permitted site needs the
// narrowest justified #[expect], citing the pin's abort site or an invariant
// making failure unreachable; see docs/rust-conventions.md.
// An expectation proves lint coverage, not correspondence with the pin.
// #[cfg(test)] modules are exempt; tests/, benches/ and examples/
// are separate crates.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]
#![cfg_attr(not(test), deny(clippy::expect_used))]
#![cfg_attr(not(test), deny(clippy::panic))]
#![cfg_attr(not(test), deny(clippy::panic_in_result_fn))]
#![cfg_attr(not(test), deny(clippy::unreachable))]
#![cfg_attr(not(test), deny(clippy::multiple_unsafe_ops_per_block))]

// The fixture doubles name this crate by its package name.
#[cfg(test)]
extern crate self as oxpinyin;

#[forbid(unsafe_code)]
#[doc(hidden)]
pub mod __internal;
#[forbid(unsafe_code)]
pub(crate) mod conversion;
pub mod dictionary;
// Not `forbid`: `editor::candidates::c_text` has the one `unsafe` body of the crate
// outside `dictionary`, under its own `expect`. The crate-level `deny` holds elsewhere.
pub mod editor;
#[cfg(test)]
#[path = "../tests/common/fixture_doubles.rs"]
#[forbid(unsafe_code)]
mod fixture_doubles;
#[forbid(unsafe_code)]
pub mod input;
#[forbid(unsafe_code)]
mod marshal;
#[forbid(unsafe_code)]
mod util;
