//! The error of each session operation that can fail.
//!
//! An operation returns an error where the pin returns failure, and where the pin
//! reads out of bounds and the register accepts a refusal instead. Where the pin
//! asserts, the operation panics, and its documentation says so under `# Panics`.

use crate::conversion::error::{EngineError, InputTooLong};

/// Why `parse` did not parse.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ParseError {
    /// The keys are longer than the segment graph can hold. The pin has no such check
    /// (register entry "Input longer than the segment graph").
    #[error("the input is too long")]
    InputTooLong,
}

/// Why a phrase segmentation did not answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum SegmentError {
    /// A bigram value has a partial item that the pin reads past.
    #[error("a bigram value would be read past its end")]
    PartialBigram,
    /// The model could not read a bigram row.
    #[error("the model could not read a bigram row")]
    ModelRead,
}

/// Why a sentence guess did not answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum GuessError {
    /// A bigram value has a partial item that the pin reads past.
    #[error("a bigram value would be read past its end")]
    PartialBigram,
    /// The model could not read a bigram row.
    #[error("the model could not read a bigram row")]
    ModelRead,
}

/// Why a candidate lookup did not fill the list.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum CandidatesError {
    /// A bigram value has a partial item that the pin reads past.
    #[error("a bigram value would be read past its end")]
    PartialBigram,
    /// The model could not read a bigram row.
    #[error("the model could not read a bigram row")]
    ModelRead,
}

/// Why a choose did not answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ChooseError {
    /// The row has no token where the path needs one.
    #[error("the row has no token")]
    NoToken,
    /// A bigram value has a partial item that the pin reads past.
    #[error("a bigram value would be read past its end")]
    PartialBigram,
    /// The model could not read a bigram row.
    #[error("the model could not read a bigram row")]
    ModelRead,
}

/// Why a predicted choose did not train.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ChoosePredictedError {
    /// A user bigram value has a partial item tail that the pin reads past
    /// (`ngram.cpp:190`, `:241`).
    #[error("a user bigram value has a partial item tail")]
    PartialBigram,
    /// The user store refused the update.
    #[error("the user store failed")]
    Store,
}

/// Why a user candidate was not removed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum RemoveError {
    /// The row has no token.
    #[error("the row has no token")]
    NoToken,
    /// A user bigram value has a partial item tail that the pin's mask reads past
    /// (`ngram.cpp:76-86`).
    #[error("a user bigram value has a partial item tail")]
    PartialBigram,
    /// The user store refused the removal.
    #[error("the user store failed")]
    Store,
}

/// Why a training did not complete. The steps before the failure stay recorded.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum TrainError {
    /// A user bigram value has a partial item tail that the pin reads past
    /// (`ngram.cpp:190`, `:241`, `:261`).
    #[error("a user bigram value has a partial item tail")]
    PartialBigram,
    /// The user store or the model refused a step.
    #[error("the user store failed")]
    Store,
}

/// Why a character offset has no answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum CharacterOffsetError {
    /// The pin's early `false`, before its walk: an empty matrix, an empty phrase, or
    /// a character with no dictionary token. The pin writes no length.
    #[error("the phrase or the matrix is empty")]
    Refused,
    /// The walk found no path: the pin's `false` after it stored the length that it
    /// reached, which is 0 (`*plength = length`, `pinyin.cpp:3238`).
    #[error("no key path pronounces the phrase")]
    NoPath,
}

/// Why `remember_user_input` remembered nothing (`pinyin_remember_user_input`,
/// `pinyin.cpp:3668-3708`). The pin returns `false` in each case.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum RememberError {
    /// The phrase is empty or has `MAX_PHRASE_LENGTH` or more characters (`:3679-3680`).
    #[error("the phrase is empty or too long")]
    PhraseLength,
    /// A character of the phrase has no token (`:3688-3694`, `:3119-3123`).
    #[error("a character of the phrase has no token")]
    NoToken,
    /// The walk over the parse stored no path, or it met a column that holds a key and
    /// a separator (`:3699-3701`). Paths that the walk stored before stay stored.
    #[error("no key path of the parse was stored")]
    NoPath,
}

impl From<InputTooLong> for ParseError {
    fn from(_: InputTooLong) -> Self {
        Self::InputTooLong
    }
}

macro_rules! lookup_error {
    ($name:ident) => {
        impl $name {
            /// The operation's error for a failure of the engine's lookup.
            pub(crate) const fn from_engine(error: EngineError) -> Self {
                match error {
                    EngineError::PartialBigram => Self::PartialBigram,
                    EngineError::ModelRead => Self::ModelRead,
                }
            }
        }
    };
}

lookup_error!(SegmentError);
lookup_error!(GuessError);
lookup_error!(CandidatesError);
lookup_error!(ChooseError);
