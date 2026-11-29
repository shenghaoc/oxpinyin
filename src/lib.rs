//! oxpinyin is an idiomatic Rust rewrite of libpinyin. It aims for close to bug-for-bug
//! compatibility with the pinned upstream release.
//!
//! The product is the C ABI: `oxpinyin-capi` provides `libpinyin` and `oxzhuyin-capi`
//! provides `libzhuyin`. [`facade`] is the Rust layer that those two crates build on.
//!
//! ## Further reading
//!
//! - [Supported external interfaces](https://github.com/shenghaoc/oxpinyin/blob/main/docs/constitution.md#external-interfaces)
//! - [Backend selection](https://github.com/shenghaoc/oxpinyin/blob/main/docs/architecture.md#backend-selection)
//! - [Upstream pin](https://github.com/shenghaoc/oxpinyin/blob/main/tools/oracle/oracle-pin.txt)
#![deny(unsafe_code)]
#![warn(missing_docs)]
// The `abi` module gives a public name to items that are otherwise crate-private, so
// the lint is exact only in a build that has the module.
#![cfg_attr(any(test, feature = "unstable-abi"), warn(unreachable_pub))]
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
// The unit tests exercise the items that the module names.
#[cfg(any(test, feature = "unstable-abi"))]
#[forbid(unsafe_code)]
pub mod abi;
#[forbid(unsafe_code)]
mod chewing_key;
#[forbid(unsafe_code)]
mod chewing_key_data;
#[forbid(unsafe_code)]
mod data;
#[forbid(unsafe_code)]
mod direct;
#[forbid(unsafe_code)]
mod engine;
#[forbid(unsafe_code)]
pub mod facade;
#[cfg(test)]
#[path = "../tests/common/fixture_doubles.rs"]
#[forbid(unsafe_code)]
mod fixture_doubles;
#[forbid(unsafe_code)]
mod full_pinyin_index;
#[forbid(unsafe_code)]
mod graph;
mod input;
#[forbid(unsafe_code)]
mod marshal;
#[forbid(unsafe_code)]
mod model;
#[forbid(unsafe_code)]
mod options;
#[forbid(unsafe_code)]
mod packed_records;
#[forbid(unsafe_code)]
mod parser;
#[forbid(unsafe_code)]
mod phrase_item;
#[forbid(unsafe_code)]
mod runtime;
#[forbid(unsafe_code)]
mod scheme;
#[forbid(unsafe_code)]
mod single_gram;
#[forbid(unsafe_code)]
mod stable_sort;
#[forbid(unsafe_code)]
mod static_strings;
mod store;
#[forbid(unsafe_code)]
mod ucs4;
#[forbid(unsafe_code)]
mod user;
#[forbid(unsafe_code)]
mod string_tables {
    use crate::options::table_row::{
        ZHUYIN_CORRECT_ETEN26, ZHUYIN_CORRECT_HSU, ZHUYIN_CORRECT_SHUFFLE, ZHUYIN_INCOMPLETE,
    };
    include!(concat!(env!("OUT_DIR"), "/string_tables.rs"));
}
#[forbid(unsafe_code)]
mod syllables;
#[forbid(unsafe_code)]
mod vocab;
#[forbid(unsafe_code)]
mod zhuyin_map;

pub use options::OptionBits;
