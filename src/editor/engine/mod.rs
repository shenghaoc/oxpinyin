//! Session state, candidate selection, constraints, training plans, and decoding.
//!
//! [`Session`] operates on dictionary and language-model views from [`crate::conversion::model`].
//! [`SessionState`] retains parse and result state; each operation binds it
//! under the context's option word.
//!
//! The option word and backend handles arrive as data. The engine has no
//! frontend key dispatch, display model or platform path discovery.

mod char_offset;
pub(crate) mod constraint;
mod cursor;
pub(crate) mod nbest;
pub(crate) mod session;

pub(crate) use crate::conversion::candidate::CandidateList;
pub(crate) use crate::conversion::candidate::rank_by_frequency;
#[cfg(test)]
pub(crate) use crate::conversion::candidate::{Candidate, CandidateKind};
pub(crate) use crate::conversion::error::EngineError;
pub(crate) use crate::conversion::error::{TrainingStop, abort_toned_incomplete};
pub use char_offset::CharacterOffset;
pub(crate) use char_offset::matrix_columns;
pub(crate) use char_offset::{MatrixColumns, character_offset_walk};
pub(crate) use char_offset::{key_pronounced_by, remember_walk};
pub(crate) use cursor::MatrixKey;
pub(crate) use cursor::lookup_offset_over_spans;
pub(crate) use cursor::{
    KeySpans, MatrixKeys, left_word_offset_over_spans, right_word_offset_over_spans,
};
pub use nbest::NbestShape;
#[cfg(any(test, feature = "unstable-abi"))]
pub use session::BEFORE_CURSOR_ANCHOR;
#[cfg(any(test, feature = "unstable-abi"))]
pub use session::RowText;
#[cfg(any(test, feature = "unstable-abi"))]
pub(crate) use session::SentencePart;
pub use session::{Law, Selection, Session, SessionState};
pub(crate) use session::{SORT_WITHOUT_SENTENCE_CANDIDATE, amplified_frequency};

#[cfg(any(test, feature = "unstable-abi"))]
pub(crate) use session::normalize_lookup_offset;
pub(crate) use session::{check_lookup_offset_range, parse_time_keys};
