//! The store writes of the libpinyin choose entry points: the unigram legs, the addon
//! promotion and the predicted-row training.

use crate::dictionary::user::{INITIAL_SEED, UnigramAdd, UserStoreError, unigram_delta};
use crate::dictionary::vocab::PhraseToken;
use crate::editor::context::Context;
use crate::editor::flavor::Pinyin;
use crate::editor::instance::Instance;
use crate::editor::predict::PredictedSource;

impl Context<Pinyin> {
    /// A choose leg that only trains the unigram of `token` with the first-selection
    /// seed (`pinyin.cpp:2523-2531`, `:2565-2575`). The pin returns `false` for
    /// `ERROR_INTEGER_OVERFLOW` alone and `true` for every other answer: a library with
    /// no sub-index (`ERROR_NO_SUB_PHRASE_INDEX`) and a missing item (`ERROR_NO_ITEM`)
    /// among them.
    pub fn choose_unigram_leg(&mut self, token: u32) -> bool {
        !matches!(
            self.runtime
                .add_unigram_outcome(token, unigram_delta(INITIAL_SEED)),
            UnigramAdd::Refused
        )
    }

    /// Removes the user phrase `token` with its readings and bigram rows
    /// (`pinyin_remove_user_candidate`, `pinyin.cpp:3734-3766`). `Ok(false)` is a
    /// missing item, phrase-table row or indexed reading.
    ///
    /// # Errors
    ///
    /// Returns [`UserStoreError`] from the user bigram mask-out.
    pub fn remove_user_phrase(&mut self, token: u32) -> Result<bool, UserStoreError> {
        self.runtime.user_store_mut().remove_user_phrase(token)
    }

    /// `pinyin_choose_candidate`'s addon promotion (`pinyin.cpp:2535-2562`): imports
    /// the addon item of `addon_token` into the default facade under the token the
    /// `ADDON_DICTIONARY` range's end holds. Returns that token. Returns `None`, with
    /// nothing promoted, when sub-index 5 is missing or this context's addon dictionary
    /// has no item for the token.
    pub(crate) fn promote_addon(
        &mut self,
        instance: &Instance<Pinyin>,
        addon_token: u32,
    ) -> Option<PhraseToken> {
        let item = instance
            .read(&self.runtime, self.live())
            .dict
            .addon_phrase_item(addon_token)?;
        let store = self.runtime.user_store_mut();
        let range_end = store.addon_promotion_range_end()?;
        // `pinyin.cpp:2547-2558`: both index adds and `add_phrase_item`
        // take this one token.
        store.promote_addon_phrase(range_end, &item).ok()?;
        Some(range_end)
    }

    /// The training of `pinyin_choose_predicted_candidate` for a prefix or bigram row
    /// with `token` (`pinyin.cpp:2591-2640`). A prefix row updates the unigram. A
    /// bigram row also updates the transition from the prefix predecessor of
    /// `instance`. Returns false for a store failure of the prefix row.
    ///
    /// # Errors
    ///
    /// Returns [`UserStoreError`] from the bigram row's store update.
    pub(crate) fn choose_predicted(
        &mut self,
        instance: &Instance<Pinyin>,
        token: u32,
        source: PredictedSource,
    ) -> Result<bool, UserStoreError> {
        let read = instance.read(&self.runtime, self.live());
        // A prefix row whose item the receiver lacks is still selectable. The
        // pin advances the loaded facade's total by 483 and ignores
        // the failing sub-index write; the prefix branch then answers true
        // without a bigram (`pinyin.cpp:2608-2616`, `phrase_index.h:628-634`;
        // #1231 ruling). The receiver decides, not the row's display string.
        if source == PredictedSource::Prefix && !read.dict.token_exists(token) {
            // An unloaded library has no sub-index: the pin returns
            // ERROR_NO_SUB_PHRASE_INDEX before touching the facade total,
            // and the prefix branch still answers true.
            if read.dict.phrase_table_token_enabled(token) {
                let _ = self
                    .runtime
                    .add_unigram_delta(token, unigram_delta(INITIAL_SEED));
            }
            return Ok(true);
        }
        let last = read.session.prefix_predecessor();
        let user = self.runtime.user_store_mut();
        match source {
            PredictedSource::Prefix => Ok(user.observe_predicted_prefix(token).is_ok()),
            PredictedSource::Bigram => user.observe_predicted(last, token).map(|_| true),
        }
    }
}
