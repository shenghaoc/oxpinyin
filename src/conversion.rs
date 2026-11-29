//! Candidates, phrase segmentation and the dictionary and language-model contracts that
//! the decoder reads.

pub(crate) mod candidate;
pub(crate) mod error;
pub(crate) mod model;
pub(crate) mod phrase;
pub(crate) mod snapshot;

pub use candidate::{Candidate, CandidateKind, CandidateList};
pub use error::EngineError;
pub use model::TokenPhrase;
pub use snapshot::{CandidateSnapshot, SnapshotRow, TextSpan};
