//! Phrase libraries, phrase tokens and text, the user store with its import and export,
//! and the storage backends.

#[forbid(unsafe_code)]
pub(crate) mod data;
pub(crate) mod io;
#[forbid(unsafe_code)]
pub(crate) mod model;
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

pub use data::{FileType, TableConfError};
pub use ucs4::PhraseText;
pub use user::is_user_token;
pub use vocab::{PHRASE_LIBRARY_COUNT, PhraseToken};
