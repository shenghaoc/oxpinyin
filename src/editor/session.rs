//! One operation's borrow of a context and an instance.

use crate::conversion::error::EngineError;
use crate::dictionary::vocab::PhraseText;
use crate::editor::candidates::{CandidateKey, CandidateRewrite, Candidates};
use crate::editor::choose::{
    ChooseError, PinyinChoice, PinyinChosen, UserCandidateRemoval, ZhuyinChoice,
};
use crate::editor::context::Context;
#[cfg(any(test, feature = "unstable-abi"))]
use crate::editor::cursor::CursorFault;
#[cfg(any(test, feature = "unstable-abi"))]
use crate::editor::cursor::KeySpan;
use crate::editor::engine::{CharacterOffset, RowText, Selection};
use crate::editor::flavor::Flavor;
use crate::editor::flavor::{
    Pinyin, PinyinCandidateKind, PinyinInputMode, Zhuyin, ZhuyinCandidateKind, ZhuyinInputMode,
};
use crate::editor::instance::PublishedRow;
use crate::editor::instance::{Instance, InstanceMut, InstanceRead};
use crate::editor::predict::{PredictedSource, PredictionFault};
use crate::input::corrections::{ChewingCorrections, PinyinCorrections};
use crate::input::parser::ChewingKey;
use crate::input::{Column, InputPos};

/// A context and one of its instances, borrowed together for one operation. Every
/// instance operation is a method of the session.
pub struct Session<'a, F: Flavor> {
    pub(crate) context: &'a mut Context<F>,
    pub(crate) instance: &'a mut Instance<F>,
}

impl<F: Flavor> Session<'_, F> {
    /// The context of this session.
    #[must_use]
    pub fn context(&self) -> &Context<F> {
        self.context
    }

    /// The context of this session, for a change.
    pub fn context_mut(&mut self) -> &mut Context<F> {
        self.context
    }

    /// The storage readers and the retained composition, for a shared operation.
    pub(crate) fn read(&self) -> InstanceRead<'_> {
        self.context.read_instance(self.instance)
    }

    /// The storage readers and the retained composition, for a change.
    pub(crate) fn bind(&mut self) -> InstanceMut<'_> {
        self.context.bind_instance(self.instance)
    }
}

impl<F: Flavor> Session<'_, F> {
    /// The rows of the last guess.
    #[must_use]
    pub fn candidates(&self) -> &Candidates<F> {
        &self.instance.candidates
    }

    /// Removes every candidate, as the pin's `_free_candidates` does at the start of a
    /// guess (`pinyin.cpp:1335-1344`).
    pub fn clear_candidates(&mut self) {
        self.instance.candidates.clear();
    }

    /// Appends the phrase-table tokens stored for `phrase` to `out`, in library order.
    pub fn phrase_tokens(&self, phrase: &PhraseText, out: &mut impl Extend<u32>) {
        self.read().phrase_tokens(phrase, out);
    }

    /// The number of phrase libraries whose phrase table is enabled: the arrays the
    /// pin's `reduce_tokens` appends from (`phrase_large_table3.h:79-95`).
    #[must_use]
    pub fn enabled_phrase_table_count(&self) -> usize {
        self.read().enabled_phrase_table_count()
    }

    /// Reads the item of `token` as the C token getters read it. Appends the bytes of
    /// its text to `out`: the stored words before the first zero, in the historical
    /// UTF-8 widths, with no NUL. A text that does not convert appends nothing.
    /// Returns `None` when no item answers.
    pub fn token_phrase(
        &self,
        token: u32,
        out: &mut impl Extend<u8>,
    ) -> Option<crate::editor::runtime::TokenPhraseInfo> {
        self.read().token_phrase(token, out)
    }

    /// The stored pronunciation count of `token`.
    #[must_use]
    pub fn token_pronunciation_count(&self, token: u32) -> Option<u32> {
        self.read().token_pronunciation_count(token)
    }

    /// Reads the `nth` stored pronunciation of `token`. Appends its packed key words
    /// to `out`, for an item that has the reading. Returns `None` when no item answers.
    pub fn token_nth_pronunciation(
        &self,
        token: u32,
        nth: usize,
        out: &mut impl Extend<u16>,
    ) -> Option<crate::editor::runtime::TokenPronunciation> {
        self.read().token_nth_pronunciation(token, nth, out)
    }

    /// The active parse's consumed input length, in its own coordinates.
    #[must_use]
    pub fn parsed_input_length(&self) -> usize {
        self.read().parsed_input_length()
    }

    /// Whether a sentence lookup has run since the last full reset.
    #[must_use]
    pub fn sentence_lookup_active(&self) -> bool {
        self.read().sentence_lookup_active()
    }

    /// Whether this instance's decoded results hold rank `rank` and row 0,
    /// which the pin's NBEST choose asserts (074a2219 `pinyin.cpp:2517-2518`).
    #[must_use]
    pub fn has_nbest_rank(&self, rank: u8) -> bool {
        self.read().has_nbest_rank(rank)
    }

    /// The phrase-segment result's token count.
    #[must_use]
    pub fn phrase_count(&self) -> usize {
        self.read().phrase_count()
    }

    /// The phrase-segment result's token at `index`, if the result has one.
    #[must_use]
    pub fn phrase_token(&self, index: usize) -> Option<u32> {
        self.read().phrase_token(index)
    }

    /// Whether training row `index` terminates `pinyin_train` at one of
    /// the pin's own aborts, after the same directory gate
    /// (`crate::editor::engine::SessionState::training_aborts`): the index past
    /// nonempty results, a stale forced phrase or a stale span, checked in
    /// the training walk's order. The prediction does not model the store's
    /// refusals: where a partial-tail refusal comes before a stale span, it
    /// predicts an abort that the walk does not reach. That cannot occur
    /// where the probe is used: a partial tail needs a planted user bigram,
    /// the store's own aborts need one or a failed container, and no C API
    /// call makes either. Reads only: the store is neither trained nor
    /// marked modified.
    #[cfg(fuzzing)]
    #[must_use]
    pub(crate) fn train_aborts(&self, index: u8) -> bool {
        self.read().train_aborts(index)
    }

    /// Whether the pin's NBEST choose of row `rank` asserts: a missing
    /// result, or a differing phrase whose constraint write answers zero
    /// (`crate::editor::engine::Session::nbest_choose_aborts`). Reads only.
    #[cfg(fuzzing)]
    #[must_use]
    pub(crate) fn nbest_choose_aborts(&self, rank: u8) -> bool {
        self.read().nbest_choose_aborts(rank)
    }

    /// The default facade item's live unigram. Missing sub-indices and slots
    /// answer `None` (074a2219 `phrase_index.h:646-652`, `pinyin.cpp:2821-2834`).
    #[must_use]
    pub fn token_unigram_frequency(&self, token: u32) -> Option<u64> {
        self.read().token_unigram_frequency(token)
    }

    /// Segment `text` and retain the result on the instance. Text that holds a NUL is
    /// segmented over its stored words.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the engine's phrase span DP.
    pub fn segment_phrases(&mut self, text: &PhraseText) -> Result<bool, EngineError> {
        self.bind().segment_phrases(text)
    }

    /// Clears the constraint at `offset`, a column of the pin's constraint
    /// array as the last validation laid it out. An offset at or past that
    /// array's length refuses (`phonetic_lookup.cpp:88-90`). Any other
    /// offset maps through that validation's keys to session coordinates.
    pub fn clear_abi_constraint(&mut self, offset: Column) -> bool {
        self.bind().clear_abi_constraint(offset.get())
    }

    /// The full reset — `pinyin_reset`/`zhuyin_reset`'s law: the parse
    /// path, the phrase result, the whole session (input, selection
    /// record, n-best rows, constraint store) and the candidates all go
    /// (`pinyin.cpp:2693-2704`, `zhuyin.cpp:1718-1729`).
    pub fn full_reset(&mut self) {
        self.bind().full_reset();
        self.instance.candidates.clear();
    }

    /// The cursor → lookup-offset law in the instance's active parse
    /// mode.
    ///
    /// Plain full pinyin walks the session's own scan matrix; the
    /// index-parsed schemes walk the index parse's key spans over the
    /// stored original input; double pinyin and zhuyin hold no zero-key
    /// columns and step the parse's key spans in original coordinates.
    ///
    /// # Errors
    ///
    /// Forwards [`EngineError`] where the pin aborts.
    pub fn lookup_offset(&self, cursor: InputPos) -> Result<Column, EngineError> {
        self.read().lookup_offset(cursor.get()).map(Column::new)
    }

    /// The word-level left-move law in the instance's active parse mode —
    /// [`Self::lookup_offset`]'s mode dispatch applied to the engine's
    /// `left_word_offset` law.
    ///
    /// # Errors
    ///
    /// Forwards [`EngineError`] where the pin aborts.
    pub fn left_offset(&self, offset: Column) -> Result<Column, EngineError> {
        self.read().left_offset(offset.get()).map(Column::new)
    }

    /// The word-level right-move law in the instance's active parse mode.
    /// `Ok(None)` is the pin's one graceful false: no key starts at the
    /// (zero-run-skipped) position.
    ///
    /// # Errors
    ///
    /// Forwards [`EngineError`] where the pin aborts.
    pub fn right_offset(&self, offset: Column) -> Result<Option<Column>, EngineError> {
        Ok(self.read().right_offset(offset.get())?.map(Column::new))
    }

    /// Whether the active parse placed a key in a non-empty input — the
    /// pin's non-empty matrix (`fill_matrix`, `phonetic_key_matrix.cpp:34-38`),
    /// answered without copying the keys.
    #[must_use]
    pub fn mode_has_keys(&self) -> bool {
        self.read().mode_has_keys()
    }

    /// The bytes the active parse consumed: the pin's `m_parsed_len`
    /// (`pinyin.cpp:1511`, `zhuyin.cpp:1034`), which every parse stores and
    /// `pinyin_reset` zeroes. Apostrophes count, keys or not, so `'''`
    /// consumes 3 with an empty matrix.
    #[must_use]
    pub fn pin_parsed_len(&self) -> InputPos {
        InputPos::new(self.read().pin_parsed_len())
    }

    /// The pin matrix's column count: `parsed_len + 1` once the parse placed
    /// a key (`fill_matrix` sizes it so, with one reserved slot), and 0
    /// while it is empty (`phonetic_key_matrix.cpp:34-38`). The pin's
    /// `PhoneticTable::get_column_size` asserts `index < columns`
    /// (`phonetic_key_matrix.h:103`), so a read at or past this count aborts.
    #[must_use]
    pub fn pin_matrix_columns(&self) -> usize {
        self.read().pin_matrix_columns()
    }

    /// Lookup byte offset → character count within `phrase` in the
    /// instance's active parse mode — the `pinyin_get_character_offset` /
    /// `zhuyin_get_character_offset` law over
    /// `Self::mode_input`'s dispatch: plain full pinyin walks the
    /// session's own scan matrix; the other modes walk their parse's keys
    /// over the stored original input. The first result is the character
    /// count on success, or `None` on refusal. `law` selects the
    /// calling facade's zero-key rule. The second result says whether
    /// the walk ran and the C facade must write its output parameter.
    ///
    /// # Errors
    ///
    /// Forwards [`EngineError`] where the pin asserts and the dictionary's
    /// backend failure.
    pub fn character_offset(
        &self,
        phrase: &crate::dictionary::vocab::PhraseText,
        offset: Column,
    ) -> Result<CharacterOffset, EngineError> {
        self.read().character_offset(phrase, offset.get(), F::LAW)
    }

    /// The first key of the column `offset` and the bytes of the input that it covers.
    /// `Ok(None)` is a column with no key.
    ///
    /// # Errors
    ///
    /// Returns the pin's zhuyin zero-column assertion as an error.
    #[cfg(any(test, feature = "unstable-abi"))]
    pub fn key_at(&self, offset: Column) -> Result<Option<KeySpan>, EngineError> {
        Ok(self
            .read()
            .abi_key_at(offset.get(), F::LAW)?
            .map(|item| KeySpan {
                key: ChewingKey::from_packed(item.packed),
                begin: InputPos::new(item.begin),
                end: InputPos::new(item.end),
            }))
    }

    /// The candidate-guess lookup offset of both facades, normalized, or
    /// the fault for the C layer.
    ///
    /// The pin's matrix holds `parsed_len + 1` columns, the last a
    /// reserved slot. `_check_offset` reads the column before the offset,
    /// and `get_column_size` asserts past the last column
    /// (`phonetic_key_matrix.h:103`). The two pins differ on that read:
    ///
    /// - Pinyin ignores `_check_offset`'s answer (`pinyin.cpp:2226`). An
    ///   offset one past the reserved slot is an ordinary lookup that
    ///   finds nothing, answered as the end-of-input lookup, and a
    ///   zero-key column before the offset is refused.
    /// - Zhuyin asserts `zero_key != key` there (`zhuyin.cpp:1441-1456`,
    ///   via `:1495` and `:1558`), so both abort.
    ///
    /// # Errors
    ///
    /// [`CursorFault::PinAssert`] where the pin asserts, and
    /// [`CursorFault::Unreadable`] where the lookup is refused.
    #[cfg(any(test, feature = "unstable-abi"))]
    pub fn abi_candidate_offset(&self, offset: Column) -> Result<Column, CursorFault> {
        self.read()
            .abi_candidate_offset(offset.get(), F::LAW)
            .map(Column::new)
    }

    /// Facade-specific left movement, retaining zhuyin.cpp:2019's typo.
    ///
    /// # Errors
    /// Returns the pin's zero-column assertion as an error.
    pub fn abi_left_offset(&self, offset: Column) -> Result<Column, EngineError> {
        self.read()
            .abi_left_offset(offset.get(), F::LAW)
            .map(Column::new)
    }

    /// Whether the session holds a composition.
    #[must_use]
    pub fn is_composing(&self) -> bool {
        self.read().is_composing()
    }

    /// Whether the last guess sorted without the sentence candidate
    /// (`SORT_WITHOUT_SENTENCE_CANDIDATE`, `pinyin.h:56`).
    #[cfg(fuzzing)]
    #[must_use]
    pub(crate) fn sorts_without_sentence_candidate(&self) -> bool {
        self.read().sorts_without_sentence_candidate()
    }

    /// The decoded phrases of n-best row `index`, while a lookup is active; `None` when
    /// the row does not exist. Each token resolves through the live
    /// phrase index now, as the pin's `convert_to_utf8` does when the caller reads the
    /// sentence (`src/lookup/lookup.cpp:37-48` at 074a2219).
    #[must_use]
    #[cfg(any(test, feature = "unstable-abi"))]
    pub fn sentence_phrases(
        &self,
        index: u8,
    ) -> Option<impl Iterator<Item = crate::marshal::SentencePhrase> + Clone + '_> {
        self.read().sentence_phrases(index)
    }

    /// Bytes of raw input the most recent parse call consumed (`m_parsed_len`).
    #[must_use]
    pub const fn parsed_len(&self) -> InputPos {
        InputPos::new(self.instance.state.parsed_len)
    }

    /// Appends the symbols of the zhuyin keyboard that `key` can start to `out`.
    pub fn in_keyboard(&self, key: u8, out: &mut impl Extend<&'static str>) {
        self.read().in_keyboard(key, out);
    }

    /// Trains the sentence row `index` into the user store.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the training walk or the store.
    pub fn train(&mut self, index: u8) -> Result<bool, EngineError> {
        self.context.train(self.instance, index)
    }
}

impl Session<'_, Pinyin> {
    /// Parses `keys` through the entry point `mode` and replaces the instance's parse.
    /// Returns the bytes of `keys` that the parse consumed, 0 on failure or empty input.
    ///
    /// The parsers read bytes, as the pin's do (`pinyin.cpp:1507-1509`). Input after the
    /// first byte sequence that is not UTF-8 is never reached.
    ///
    /// - [`PinyinInputMode::FullPinyin`]: the parse-time matrix applies resplit, inner
    ///   split and fuzzy expansion (`pinyin.cpp:1514-1520` at 074a2219).
    /// - [`PinyinInputMode::DoublePinyin`]: the context's double-pinyin scheme under the
    ///   full option word.
    /// - [`PinyinInputMode::Chewing`]: the context's zhuyin scheme with the zhuyin
    ///   corrections masked.
    pub fn parse(&mut self, mode: PinyinInputMode, keys: &[u8]) -> usize {
        let text = utf8_prefix(keys);
        match mode {
            PinyinInputMode::FullPinyin => {
                // The plain full-pinyin auxiliary text renders the keys of this parse.
                self.instance.state.parse_options = self.context.options;
                self.bind().parse_full_more(text)
            }
            PinyinInputMode::DoublePinyin => self.bind().parse_double_more(text),
            PinyinInputMode::Chewing => self
                .bind()
                .parse_chewing_more(text, ChewingCorrections::Masked),
        }
    }

    /// The one-key full-pinyin probe (`pinyin_parse_full_pinyin`) under the context's
    /// option word. `None` is the pin's `false`. A key that is not UTF-8 parses as the
    /// empty key.
    #[must_use]
    pub fn parse_one_full_pinyin(&self, key: &[u8]) -> Option<ChewingKey> {
        self.read()
            .parse_one_full_pinyin(scalar_key(key), PinyinCorrections::FromOptions)
    }

    /// The one-key double-pinyin probe (`pinyin_parse_double_pinyin`), over the context's
    /// double scheme and the raw option word. `None` is the pin's `false`.
    #[must_use]
    pub fn parse_one_double_pinyin(&self, key: &[u8]) -> Option<ChewingKey> {
        self.read().parse_one_double_pinyin(scalar_key(key))
    }

    /// The one-key chewing probe (`pinyin_parse_chewing`) with the context's zhuyin
    /// scheme and the zhuyin corrections masked. `None` is the pin's `false`.
    #[must_use]
    pub fn parse_one_chewing(&self, key: &[u8]) -> Option<ChewingKey> {
        self.read()
            .parse_one_chewing(scalar_key(key), ChewingCorrections::Masked)
    }

    // pinyin_guess_sentence, pinyin.cpp:1372-1387.
    /// Runs the n-best sentence lookup. A parse without keys validates against the empty
    /// matrix, keeps the previous sentence rows and answers `false`.
    ///
    /// This method stores no prediction prefix. [`Self::guess_sentence_with_prefix`]
    /// stores the tokens that its prefix resolves to, and it does so even when the
    /// parse has no key, so the two differ when no prefix is given too.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the lookup.
    pub fn guess_sentence(&mut self) -> Result<bool, EngineError> {
        let matrix_has_keys = self.mode_has_keys();
        self.bind().guess_sentence_with_matrix(matrix_has_keys)
    }

    // pinyin_guess_sentence_with_prefix, pinyin.cpp:1426-1442.
    /// Runs the sentence lookup seeded with the tokens that `prefix` resolves to, and
    /// stores those tokens as the prediction prefixes. `None` resolves to no token.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the lookup.
    ///
    /// # Aborts
    ///
    /// Aborts where the pin's `_compute_prefixes` asserts: more than four tokens for one
    /// prefix suffix (`phrase_large_table3.h:95`).
    pub fn guess_sentence_with_prefix(
        &mut self,
        prefix: Option<&PhraseText>,
    ) -> Result<bool, EngineError> {
        let matrix_has_keys = self.mode_has_keys();
        self.bind()
            .guess_sentence_with_prefix(prefix, matrix_has_keys)
    }

    /// Starts a libpinyin candidate guess: stores `sort_option` when the parse matrix
    /// holds a key. Returns whether the guess can look up, which needs a key and a
    /// composition.
    pub fn begin_candidate_guess(&mut self, sort_option: u32) -> bool {
        self.bind().begin_pinyin_candidate_guess(sort_option)
    }

    /// Runs the libpinyin candidate lookup and adds its rows to the candidates.
    /// `offset` is the caller's offset and `normalized` is that offset after
    /// `Self::abi_candidate_offset`. Each row has its span in the coordinates of
    /// `offset`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the engine's lookup. No row is added.
    pub fn lookup_candidates(
        &mut self,
        offset: Column,
        normalized: Column,
    ) -> Result<(), EngineError> {
        let (mut view, candidates) = self
            .instance
            .bind_candidates(&self.context.runtime, self.context.live());
        view.publish_pinyin_candidates(offset.get(), normalized.get(), candidates)
    }

    /// Runs `pinyin_guess_predicted_candidates` (`pinyin.cpp:2411-2451`): removes the
    /// candidates, stores the prefix tokens, then adds each predicted row in its final
    /// order. Returns false, with no row, for a missing prefix or a prefix that resolves
    /// to no token.
    ///
    /// # Errors
    ///
    /// Returns [`PredictionFault`] when the gram walk refuses. No row is added.
    ///
    /// # Aborts
    ///
    /// Aborts where the pin asserts: more than four tokens for one prefix suffix, the
    /// gram faults of the walk, and a bigram row ranked under a zero unigram total.
    pub fn guess_predicted(
        &mut self,
        prefix: Option<&PhraseText>,
    ) -> Result<bool, PredictionFault> {
        // `table.conf`'s lambda, as the pin's `gfloat` scan reads it (`table_info.cpp:220`).
        let lambda = self.context.runtime.table_conf().lambda_f32();
        let (mut view, candidates) = self
            .instance
            .bind_candidates(&self.context.runtime, self.context.live());
        // Prediction frees the previous list first (074a2219 `pinyin.cpp:2420`).
        candidates.clear();
        view.publish_predicted(prefix, lambda, candidates)
    }

    /// Runs `pinyin_guess_predicted_candidates_with_punctuations`
    /// (`pinyin.cpp:2454-2498`): [`Self::guess_predicted`], then the punctuations of the
    /// prefix tokens in front of its rows. The pin answers true after the prepend, even
    /// when the prefix matched no phrase.
    ///
    /// # Errors
    ///
    /// Returns [`PredictionFault`] when the gram walk refuses. No row is added.
    ///
    /// # Aborts
    ///
    /// Aborts where [`Self::guess_predicted`] aborts.
    pub fn guess_predicted_with_punctuations(
        &mut self,
        prefix: Option<&PhraseText>,
    ) -> Result<bool, PredictionFault> {
        self.guess_predicted(prefix)?;
        // The pin walks `m_prefixes` as the prediction left it (`pinyin.cpp:2463`).
        let (view, candidates) = self
            .instance
            .bind_candidates(&self.context.runtime, self.context.live());
        view.publish_punctuations(candidates);
        Ok(true)
    }

    /// Runs `pinyin_choose_candidate` (`pinyin.cpp:2501-2588`) for a row with `key` and
    /// `kind`, on this instance. `offset` is the offset of the guess that made the row.
    /// The row can be a row of a different instance: the pin reads only these values.
    ///
    /// - An n-best row applies the differences from the best sentence.
    /// - A longer row, or any row after a guess that sorted without the sentence
    ///   candidate, trains only the unigram.
    /// - An addon row promotes its item, then goes on as a normal row.
    /// - Any other row writes its constraint over its own span.
    ///
    /// The call does not change the candidates. Give [`PinyinChosen::rewrite`] to
    /// [`Candidate::apply`](crate::editor::Candidate::apply) on the chosen row.
    pub fn choose_candidate(
        &mut self,
        offset: Column,
        key: CandidateKey,
        kind: PinyinCandidateKind,
    ) -> PinyinChosen {
        let mut rewrite = None;
        let choice = self.choose_row(offset, key, kind, &mut rewrite);
        PinyinChosen { choice, rewrite }
    }

    fn choose_row(
        &mut self,
        offset: Column,
        key: CandidateKey,
        kind: PinyinCandidateKind,
        rewrite: &mut Option<CandidateRewrite<Pinyin>>,
    ) -> Result<PinyinChoice, ChooseError> {
        match kind {
            // The pin asserts that the row is not a predicted bigram or prefix row
            // (`pinyin.cpp:2507`): those go to `pinyin_choose_predicted_candidate`.
            PinyinCandidateKind::PredictedBigram | PinyinCandidateKind::PredictedPrefix => {
                return Err(ChooseError::PinAssert);
            }
            PinyinCandidateKind::NbestMatch => {
                // `check_result(results.get_result(0, best))` and
                // `check_result(results.get_result(m_nbest_index, other))`
                // (`pinyin.cpp:2517-2518`): both are `assert`s.
                if !self.read().has_nbest_rank(key.nbest_index) {
                    return Err(ChooseError::PinAssert);
                }
                self.bind().select_nbest_rank(key.nbest_index);
                return Ok(PinyinChoice::Sentence);
            }
            PinyinCandidateKind::Longer => {
                let token = key.token.ok_or(ChooseError::Failed)?;
                return Ok(PinyinChoice::Unigram(
                    self.context.choose_unigram_leg(token),
                ));
            }
            PinyinCandidateKind::Normal
            | PinyinCandidateKind::Addon
            | PinyinCandidateKind::PredictedPunctuation => {}
        }
        let mut token = key.token;
        let mut text = RowText::Resolve;
        if kind == PinyinCandidateKind::Addon {
            // The promotion (`pinyin.cpp:2532-2561`) copies this context's addon item
            // into its default facade and rewrites the row to a normal row at the new
            // token. Two paths promote nothing and rewrite nothing: sub-index 5 is
            // missing (`phrase_index.cpp:610-613`), or this context's addon dictionary
            // has no item for the token.
            match key
                .token
                .and_then(|addon| self.context.promote_addon(self.instance, addon))
            {
                Some(promoted) => {
                    token = Some(promoted);
                    *rewrite = Some(CandidateRewrite::new(PinyinCandidateKind::Normal, promoted));
                }
                None => text = RowText::Empty,
            }
        }
        // The `SORT_WITHOUT_SENTENCE_CANDIDATE` leg (`pinyin.cpp:2565-2576`), reached
        // after the addon promotion as the pin's dispatch falls through to it.
        if self.read().sorts_without_sentence_candidate() {
            if offset != Column::START {
                // The pin's `assert(0 == offset)` (`:2566`), after the addon promotion
                // above, which is in memory.
                return Err(ChooseError::PinAssert);
            }
            // The row's `m_token`, the null token for a predicted punctuation row:
            // library 0 is reserved and never loaded, so the add meets no sub-index and
            // the pin answers `true` (`phrase_index.h:628-635`).
            return Ok(PinyinChoice::Unigram(
                self.context.choose_unigram_leg(token.unwrap_or(0)),
            ));
        }
        let Some(token) = token else {
            return match self.bind().choose_tokenless() {
                Ok(()) => Ok(PinyinChoice::Span(0)),
                Err(_) => Err(ChooseError::Failed),
            };
        };
        let (begin, end) = (key.begin.get() as u16, key.end.get() as u16);
        match self.bind().select_published(&PublishedRow {
            begin,
            end,
            token,
            text,
        }) {
            // `add_constraint` refused the span: `len = 0` (`phonetic_lookup.cpp:64-65`).
            Ok(Selection::Refused) => Ok(PinyinChoice::Span(0)),
            // The length that `add_constraint` wrote: `m_end - m_begin` of the row's
            // own span (`pinyin.cpp:2582-2590`, `phonetic_lookup.cpp:61-86`).
            Ok(Selection::Continued | Selection::Completed) => Ok(PinyinChoice::Span(
                usize::from(end).wrapping_sub(usize::from(begin)),
            )),
            Err(_) => Err(ChooseError::Failed),
        }
    }

    /// Runs `pinyin_choose_predicted_candidate` (`pinyin.cpp:2591-2640`) for a row with
    /// `key` and `kind`. A punctuation row answers true without training. A prefix row
    /// updates the unigram. A bigram row also updates the transition from the prefix
    /// predecessor of this instance. Returns false for a row with no token and for a
    /// store failure of a prefix row.
    ///
    /// # Errors
    ///
    /// Returns [`ChooseError::PinAssert`] for a row of another kind (`pinyin.cpp:2593`),
    /// and [`ChooseError::Store`] from the store update of a bigram row.
    pub fn choose_predicted_candidate(
        &mut self,
        key: CandidateKey,
        kind: PinyinCandidateKind,
    ) -> Result<bool, ChooseError> {
        let source = match kind {
            PinyinCandidateKind::PredictedPrefix => PredictedSource::Prefix,
            PinyinCandidateKind::PredictedBigram => PredictedSource::Bigram,
            // "The punctuation candidate does not have the frequency."
            PinyinCandidateKind::PredictedPunctuation => return Ok(true),
            PinyinCandidateKind::NbestMatch
            | PinyinCandidateKind::Normal
            | PinyinCandidateKind::Addon
            | PinyinCandidateKind::Longer => return Err(ChooseError::PinAssert),
        };
        let Some(token) = key.token else {
            return Ok(false);
        };
        self.context
            .choose_predicted(self.instance, token, source)
            .map_err(ChooseError::Store)
    }

    /// Runs `pinyin_remove_user_candidate` (`pinyin.cpp:3726-3768`) for a row with `key`
    /// and `kind`: removes the item of the row, its pronunciations and its frequency
    /// data from the context.
    ///
    /// # Errors
    ///
    /// Returns [`ChooseError::PinAssert`] for a row that is not a normal row of the user
    /// dictionary (`pinyin.cpp:3734`, `:3738`), and [`ChooseError::Store`] from the user
    /// bigram mask-out.
    pub fn remove_user_candidate(
        &mut self,
        key: CandidateKey,
        kind: PinyinCandidateKind,
    ) -> Result<UserCandidateRemoval, ChooseError> {
        if kind != PinyinCandidateKind::Normal {
            return Err(ChooseError::PinAssert);
        }
        let Some(token) = key.token else {
            return Ok(UserCandidateRemoval::NoToken);
        };
        if !crate::dictionary::is_user_token(token) {
            return Err(ChooseError::PinAssert);
        }
        match self.context.remove_user_phrase(token) {
            Ok(true) => Ok(UserCandidateRemoval::Removed),
            Ok(false) => Ok(UserCandidateRemoval::MissingItem),
            Err(error) => Err(ChooseError::Store(error)),
        }
    }

    /// Writes the text of `pinyin_get_full_pinyin_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3381-3438`) into `out`: the prefix, the middle, then the postfix.
    /// `Ok(false)` is an empty key matrix, with nothing written.
    ///
    /// # Errors
    ///
    /// Returns the error of `out`.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts.
    pub fn full_pinyin_aux_text(
        &self,
        cursor: InputPos,
        out: &mut impl core::fmt::Write,
    ) -> Result<bool, core::fmt::Error> {
        self.read()
            .full_pinyin_aux_text(cursor.get(), self.instance.state.parse_options, out)
    }

    /// Writes the text of `pinyin_get_double_pinyin_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3441-3515`) into `out`. `Ok(false)` is an empty key matrix.
    ///
    /// # Errors
    ///
    /// Returns the error of `out`.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts. A split beyond the
    /// two bytes of a double-pinyin syllable also aborts.
    pub fn double_pinyin_aux_text(
        &self,
        cursor: InputPos,
        out: &mut impl core::fmt::Write,
    ) -> Result<bool, core::fmt::Error> {
        self.read().double_pinyin_aux_text(cursor.get(), out)
    }

    /// Writes the text of `pinyin_get_chewing_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3518-3576`) into `out`. `Ok(false)` is an empty key matrix.
    ///
    /// # Errors
    ///
    /// Returns the error of `out`.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts.
    pub fn chewing_aux_text(
        &self,
        cursor: InputPos,
        out: &mut impl core::fmt::Write,
    ) -> Result<bool, core::fmt::Error> {
        self.read().chewing_aux_text(cursor.get(), out)
    }

    /// Remembers `phrase` for each matching path through the current parse
    /// (`Context::remember_user_input`).
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] when a lookup of the walk fails.
    pub fn remember_user_input(
        &mut self,
        phrase: &PhraseText,
        count: Option<u64>,
    ) -> Result<bool, EngineError> {
        self.context
            .remember_user_input(self.instance, phrase, count)
    }
}

impl Session<'_, Zhuyin> {
    /// Parses `keys` through the entry point `mode` and replaces the instance's parse.
    /// Returns the bytes of `keys` that the parse consumed, 0 on failure or empty input.
    ///
    /// The parsers read bytes, as the pin's do. Input after the first byte sequence
    /// that is not UTF-8 is never reached.
    ///
    /// - [`ZhuyinInputMode::FullPinyin`]: the parse-time matrix applies fuzzy expansion
    ///   after the fill (`zhuyin.cpp:1036-1038` at 074a2219).
    /// - [`ZhuyinInputMode::Chewing`]: the context's zhuyin scheme with the corrections
    ///   of the option word.
    pub fn parse(&mut self, mode: ZhuyinInputMode, keys: &[u8]) -> usize {
        let text = utf8_prefix(keys);
        match mode {
            ZhuyinInputMode::FullPinyin => self.bind().parse_full_more_zhuyin(text),
            ZhuyinInputMode::Chewing => self
                .bind()
                .parse_chewing_more(text, ChewingCorrections::FromOptions),
        }
    }

    /// The one-key full-pinyin probe (`zhuyin_parse_full_pinyin`) with the pinyin
    /// corrections masked. `None` is the pin's `false`.
    #[must_use]
    pub fn parse_one_full_pinyin(&self, key: &[u8]) -> Option<ChewingKey> {
        self.read()
            .parse_one_full_pinyin(scalar_key(key), PinyinCorrections::Masked)
    }

    /// The one-key chewing probe (`zhuyin_parse_chewing`) with the context's zhuyin
    /// scheme and the corrections of the option word. `None` is the pin's `false`.
    #[must_use]
    pub fn parse_one_chewing(&self, key: &[u8]) -> Option<ChewingKey> {
        self.read()
            .parse_one_chewing(scalar_key(key), ChewingCorrections::FromOptions)
    }

    // zhuyin_guess_sentence, zhuyin.cpp:895-910.
    /// Runs the n-best sentence lookup. A parse without keys validates against the empty
    /// matrix, keeps the previous sentence rows and answers `false`.
    ///
    /// This method stores no prediction prefix. [`Self::guess_sentence_with_prefix`]
    /// stores the tokens that its prefix resolves to, and it does so even when the
    /// parse has no key, so the two differ when no prefix is given too.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the lookup.
    pub fn guess_sentence(&mut self) -> Result<bool, EngineError> {
        let matrix_has_keys = self.matrix_has_keys();
        self.bind().guess_sentence_with_matrix(matrix_has_keys)
    }

    // zhuyin_guess_sentence_with_prefix, zhuyin.cpp:945-961.
    /// Runs the sentence lookup seeded with the tokens that `prefix` resolves to, and
    /// stores those tokens as the prediction prefixes. `None` resolves to no token.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the lookup.
    ///
    /// # Aborts
    ///
    /// Aborts where the pin's `_compute_prefixes` asserts: more than four tokens for one
    /// prefix suffix (`phrase_large_table3.h:95`).
    pub fn guess_sentence_with_prefix(
        &mut self,
        prefix: Option<&PhraseText>,
    ) -> Result<bool, EngineError> {
        let matrix_has_keys = self.matrix_has_keys();
        self.bind()
            .guess_sentence_with_prefix(prefix, matrix_has_keys)
    }

    /// Whether the libzhuyin parse matrix holds a key.
    #[must_use]
    pub fn matrix_has_keys(&self) -> bool {
        self.read().zhuyin_matrix_has_keys()
    }

    /// Runs the libzhuyin candidate lookup at `normalized`, the caller's offset after
    /// `Self::abi_candidate_offset`, and adds its rows to the candidates: the spans that
    /// end at the offset before the cursor, the spans that start at it after the cursor.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the engine's lookup. No row is added.
    pub fn lookup_candidates(
        &mut self,
        normalized: Column,
        before_cursor: bool,
    ) -> Result<(), EngineError> {
        let (mut view, candidates) = self
            .instance
            .bind_candidates(&self.context.runtime, self.context.live());
        view.publish_zhuyin_candidates(normalized.get(), before_cursor, candidates)
    }

    /// Runs `zhuyin_choose_candidate` (`zhuyin.cpp:1635-1666`) for a row with `key` and
    /// `kind`, on this instance. The row can be a row of a different instance: the pin
    /// reads only these values. The best sentence changes nothing. A phrase row
    /// validates the constraints, writes its token over its own span and validates
    /// again. The method takes no offset: the pin returns its `offset` argument only for
    /// a kind that no row has (`:1664`).
    ///
    /// # Errors
    ///
    /// Returns [`ChooseError::Failed`] when the constraint walk fails.
    pub fn choose_candidate(
        &mut self,
        key: CandidateKey,
        kind: ZhuyinCandidateKind,
    ) -> Result<ZhuyinChoice, ChooseError> {
        // The pin's `guint16` bounds (`zhuyin.cpp:83-84`): the constraint and the answer
        // read the same two values.
        let (begin, end) = (key.begin.get() as u16, key.end.get() as u16);
        let answer = match kind {
            // `matrix.size() - 1`, with the constraints left alone (`:1643-1644`).
            ZhuyinCandidateKind::BestMatch => return Ok(ZhuyinChoice::Sentence),
            ZhuyinCandidateKind::NormalAfterCursor => Column::new(usize::from(end)),
            ZhuyinCandidateKind::NormalBeforeCursor => Column::new(usize::from(begin)),
        };
        let outcome = match key.token {
            Some(token) => self.bind().select_published(&PublishedRow {
                begin,
                end,
                token,
                text: RowText::Resolve,
            }),
            None => self.bind().refuse_selection(),
        };
        match outcome {
            Ok(_) => Ok(ZhuyinChoice::Cursor(answer)),
            Err(_) => Err(ChooseError::Failed),
        }
    }
}

/// The longest prefix of `keys` that is UTF-8: what follows an invalid sequence is
/// never parsed.
fn utf8_prefix(keys: &[u8]) -> &str {
    match core::str::from_utf8(keys) {
        Ok(text) => text,
        Err(error) => core::str::from_utf8(&keys[..error.valid_up_to()]).unwrap_or_default(),
    }
}

/// One key spelling, or the empty key when the bytes are not UTF-8.
fn scalar_key(key: &[u8]) -> &str {
    core::str::from_utf8(key).unwrap_or_default()
}
