//! [`UserModel`] wiring for [`UserStore`].
//!
//! This implements the `oxpinyin` seam: `observe` records training,
//! and the stored counts are exposed as
//! [`crate::dictionary::model::UserCountDelta`] for the decode-time additive merge.
//! The seam carries counts only: decode reads them through the language
//! model, because a score added after the λ blend would be a new weighting
//! scheme.
//!
//! T3 types the seam with the engine's vocabulary token
//! ([`PhraseToken`], `docs/design/editor.md#the-engine-session`): the engine's
//! training walk passes the recorded sentence to
//! `observe`, and the engine never interprets
//! the numeric value. The store itself stays keyed on the raw `u32`
//! `phrase_token_t` layout; the impl converts at the seam.

use crate::dictionary::model::UserModel;
use crate::dictionary::vocab::PhraseToken;

use crate::dictionary::user::store::{UserStore, UserStoreError};
use crate::dictionary::vocab::SENTENCE_START;

impl UserModel for UserStore {
    type Error = UserStoreError;

    /// Record an accepted `token` after `history` via the training-selection
    /// path (`docs/design/dictionary.md#training-and-edits`). The predecessor is the last token of `history`, or
    /// [`SENTENCE_START`] when `history` is empty.
    fn observe(&mut self, history: &[PhraseToken], token: &PhraseToken) -> Result<(), Self::Error> {
        let last = history.last().map_or(SENTENCE_START, |t| *t);
        self.observe_selection(last, *token)?;
        Ok(())
    }

    fn observe_with_keys(
        &mut self,
        last: Option<PhraseToken>,
        token: &PhraseToken,
        readings: &mut impl crate::dictionary::model::ReadingWalk,
    ) -> Result<(), Self::Error> {
        let last = last.unwrap_or(SENTENCE_START);
        let seed = self.observe_selection(last, *token)?;
        self.train_pronunciations(*token, readings, seed);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
