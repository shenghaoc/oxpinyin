//! Candidates and their ranking, the n-best sentence decoder with its constraints, and
//! phrase segmentation.

pub(crate) mod candidate;
pub(crate) mod constraint;
pub(crate) mod error;
pub(crate) mod nbest;
pub(crate) mod phrase;
pub(crate) mod snapshot;

pub use candidate::{Candidate, CandidateKind, CandidateList};
pub use error::EngineError;
pub use snapshot::{CandidateSnapshot, SnapshotRow, TextSpan};
