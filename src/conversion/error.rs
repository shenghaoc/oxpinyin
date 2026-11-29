//! Engine failures.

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

/// The value of `run`, or the pin site of the assert that it panics at. Any other panic
/// goes on. A test of several assert sites reads them as values with it.
#[cfg(test)]
pub(crate) fn pin_site_of<T>(run: impl FnOnce() -> T) -> Result<T, String> {
    let payload = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(value) => return Ok(value),
        Err(payload) => payload,
    };
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
        })
        .unwrap_or_default();
    match message.strip_prefix("the pin asserts at ") {
        Some(site) => Err(site.to_owned()),
        None => std::panic::resume_unwind(payload),
    }
}

#[cfg(test)]
mod tests;
