//! The store writes of the libpinyin choose entry points: the unigram legs, the addon
//! promotion and the predicted-row training.

use crate::dictionary::user::{INITIAL_SEED, UnigramAdd, UserStoreError, unigram_delta};
use crate::dictionary::vocab::PhraseToken;
use crate::editor::candidates::CandidateRewrite;
use crate::editor::context::Context;
use crate::editor::flavor::Pinyin;
use crate::editor::instance::Instance;
use crate::editor::predict::PredictedSource;
use crate::input::Column;

/// Why a choose did not answer.
#[derive(Debug)]
pub enum ChooseError {
    /// The pin asserts on this call: a row of a kind that the entry point does not
    /// take, an n-best row whose result the instance does not hold, or a nonzero offset
    /// on the path that trains only the unigram.
    PinAssert,
    /// The constraint walk failed, or the row has no token where the path needs one.
    Failed,
    /// The user store refused the change.
    Store(UserStoreError),
}

/// What `pinyin_remove_user_candidate` did (`pinyin.cpp:3726-3768`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UserCandidateRemoval {
    /// The item, its pronunciations and its frequency data are gone.
    Removed,
    /// The row has no token. Nothing was removed.
    NoToken,
    /// The item, its phrase-table row or an indexed reading is missing. The pin asserts
    /// there (`pinyin.cpp:3743`, `:3750`, `:3759`).
    MissingItem,
}

/// What `pinyin_choose_candidate` did (`pinyin.cpp:2501-2588`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PinyinChoice {
    /// The differences between the chosen sentence and the best sentence are now
    /// constraints. The pin answers the last column of the matrix.
    Sentence,
    /// The call trained only the unigram of the row. The value is false for a frequency
    /// overflow.
    Unigram(bool),
    /// The call wrote a constraint of this many columns, or none for 0. The pin answers
    /// the caller's offset plus this length.
    Span(usize),
}

/// What `zhuyin_choose_candidate` did (`zhuyin.cpp:1635-1666`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ZhuyinChoice {
    /// The best sentence: no constraint changes. The pin answers the last column of the
    /// matrix.
    Sentence,
    /// A phrase row: the pin answers this column, the end of an after-cursor row or the
    /// begin of a before-cursor row, whether the constraint was written or refused.
    Cursor(Column),
}

/// The result of `pinyin_choose_candidate` and the change that it makes to the row.
#[derive(Debug)]
pub struct PinyinChosen {
    /// What the call did.
    pub choice: Result<PinyinChoice, ChooseError>,
    /// What the pin writes to the chosen row: an addon row that the call promoted
    /// becomes a normal row with the new token (`pinyin.cpp:2559-2562`). The pin writes
    /// it before the steps that can fail.
    pub rewrite: Option<CandidateRewrite<Pinyin>>,
}

impl Context<Pinyin> {
    /// A choose leg that only trains the unigram of `token` with the first-selection
    /// seed (`pinyin.cpp:2523-2531`, `:2565-2575`). The pin returns `false` for
    /// `ERROR_INTEGER_OVERFLOW` alone and `true` for every other answer: a library with
    /// no sub-index (`ERROR_NO_SUB_PHRASE_INDEX`) and a missing item (`ERROR_NO_ITEM`)
    /// among them.
    pub(crate) fn choose_unigram_leg(&mut self, token: u32) -> bool {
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
    pub(crate) fn remove_user_phrase(&mut self, token: u32) -> Result<bool, UserStoreError> {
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
