//! Engine failures.

/// The pin's own training abort (`check_result` and `assert` both abort in
/// the reference build, 074a2219 `src/include/pinyin_utils.h:27-31`): the
/// index past nonempty results (`pinyin.cpp:2684`), a forced phrase whose
/// token differs from the decoded result's (`phonetic_lookup.h:868`), or a
/// span outside the current matrix: past its end, or starting or ending on
/// an empty column (`storage/phonetic_key_matrix.cpp:661`, `:663`, `:664`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PinAbort;

/// Why `pinyin_train`'s walk stopped before its end
/// ([`crate::editor::engine::SessionState::train`]). The steps before the stop
/// stay recorded, as the pin's do.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum TrainingStop<E> {
    /// The pin's own training abort. Production terminates on it.
    PinAbort,
    /// The user model refused the step.
    User(E),
}

impl<E> From<PinAbort> for TrainingStop<E> {
    fn from(_: PinAbort) -> Self {
        Self::PinAbort
    }
}

/// The input is longer than the segment graph can hold
/// (`crate::input::graph::MAX_GRAPH_POSITION` bytes). The pin has no such limit.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct InputTooLong;

/// What a lookup can fail at without a pin assert. Each public method maps it to the
/// error enum of its own operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum EngineError {
    /// A lookup would read past a predecessor's bigram value: a partial
    /// item the merge consumes (`ngram.cpp:318-349`), or a `get_freq` or
    /// `search` walk (`:241-248`, `:167-173`) that leaves the value. The pin reads
    /// past it.
    #[error("reading a predecessor's bigram leaves its value")]
    PartialBigram,
    /// The model could not read a bigram row.
    #[error("the model could not read a bigram row")]
    ModelRead,
}

/// What an offset law found. Most callers assert on it, as the pin does. The
/// libpinyin candidate lookup ignores the zero-key answer (`pinyin.cpp:2226`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum OffsetFault {
    /// The offset is past the columns of the matrix: the pin's `get_column_size`
    /// asserts (`phonetic_key_matrix.h:103`).
    OutOfRange {
        /// The offset the caller asked for.
        offset: usize,
        /// The last offset the matrix holds.
        len: usize,
    },
    /// The column before the offset holds one zero key: the shape that
    /// `_check_offset` reports (`pinyin.cpp:2175`, `zhuyin.cpp:1453`).
    ZeroKey,
}

/// The pin's table-search assert over `keys` (with their typed `tones`):
/// the first initial-only key, if any, must carry no tone
/// (`contains_incomplete_pinyin` returns at the first one,
/// `pinyin_phrase3.h:148-154`; the search asserts
/// `CHEWING_ZERO_TONE == key.m_tone`, `:152` at 074a2219).
///
/// # Aborts
///
/// Terminates where the pin's assert fires: the first initial-only key
/// carries a tone.
pub(crate) fn abort_toned_incomplete(keys: &[crate::dictionary::vocab::SyllableKey], tones: &[u8]) {
    let first = keys
        .iter()
        .position(|key| key.completeness() == crate::input::parser::Completeness::Partial);
    assert!(
        !first.is_some_and(|index| tones.get(index).is_some_and(|tone| *tone != 0)),
        "the pin asserts at pinyin_phrase3.h:152"
    );
}

impl EngineError {
    /// The lookup refusal for a [`crate::dictionary::single_gram::GramFault`] met on a merged row.
    ///
    /// # Aborts
    ///
    /// Terminates on [`crate::dictionary::single_gram::GramFault::Short`] — a stored system or user
    /// bigram value shorter than its `guint32` total, whose total
    /// `merge_single_gram` (`ngram.cpp:303-304`), `SingleGram::search`
    /// (`:165`), `get_total_freq` (`:49`) or the `DYNAMIC_ADJUST` term
    /// (`pinyin.cpp:1848`, `zhuyin.cpp:1250`) reads through
    /// `memory_chunk.h:390`.
    #[must_use]
    pub(crate) fn lookup_gram(fault: crate::dictionary::single_gram::GramFault) -> Self {
        assert!(
            fault != crate::dictionary::single_gram::GramFault::Short,
            "the pin asserts at memory_chunk.h:390"
        );
        match fault {
            // Not reached: the assert above.
            crate::dictionary::single_gram::GramFault::Short => std::process::abort(),
            crate::dictionary::single_gram::GramFault::OverRead => Self::PartialBigram,
        }
    }

    /// A model failure while reading a bigram row.
    ///
    /// # Panics
    ///
    /// Panics where the model reports the read that failed after its size check:
    /// Kyoto Cabinet's `Bigram::load` asserts there (`ngram_kyotodb.cpp:138-139` at
    /// 074a2219).
    pub(crate) fn row_read<L>(model: &L, error: &L::Error) -> Self
    where
        L: crate::dictionary::model::LanguageModel + ?Sized,
    {
        assert!(
            !model.is_read_after_check(error),
            "the pin asserts at ngram_kyotodb.cpp:138-139"
        );
        Self::ModelRead
    }
}

#[cfg(test)]
mod tests;
