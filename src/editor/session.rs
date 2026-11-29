//! One operation's borrow of a context and an instance.

use crate::conversion::candidate::CandidateList;
use crate::conversion::error::EngineError;
use crate::dictionary::user::UserStoreError;
use crate::dictionary::vocab::{PhraseText, PhraseToken};
use crate::editor::aux_text::AuxText;
use crate::editor::context::Context;
#[cfg(any(test, feature = "unstable-abi"))]
use crate::editor::cursor::AbiItem;
#[cfg(any(test, feature = "unstable-abi"))]
use crate::editor::cursor::CursorFault;
use crate::editor::engine::{CharacterOffset, Selection};
use crate::editor::flavor::Flavor;
use crate::editor::flavor::{Pinyin, Zhuyin};
#[cfg(any(test, feature = "unstable-abi"))]
use crate::editor::instance::PublishedRow;
use crate::editor::instance::published_bound;
use crate::editor::instance::{Instance, InstanceMut, InstanceRead};
use crate::editor::lookup::CandidateLookup;
use crate::editor::predict::{PredictedRow, PredictedSource, PredictionFault};
use crate::input::corrections::{ChewingCorrections, PinyinCorrections};
use crate::input::parser::ChewingKey;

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
    /// Ends a guess whose rows were published from `window`, each with its
    /// own span: the window goes back to the session for its storage.
    pub fn publish_window(&mut self, window: CandidateList) {
        self.bind().publish_window(window)
    }

    /// The phrase-table tokens stored for `phrase`, in library order.
    #[must_use]
    pub fn phrase_tokens(&self, phrase: &PhraseText) -> Vec<u32> {
        self.read().phrase_tokens(phrase)
    }

    /// The number of phrase libraries whose phrase table is enabled: the arrays the
    /// pin's `reduce_tokens` appends from (`phrase_large_table3.h:79-95`).
    #[must_use]
    pub fn enabled_phrase_table_count(&self) -> usize {
        self.read().enabled_phrase_table_count()
    }

    /// The stored length and text of `token`'s item, as the C token getters
    /// read them.
    #[must_use]
    pub fn token_phrase(&self, token: u32) -> Option<crate::editor::runtime::TokenPhrase> {
        self.read().token_phrase(token)
    }

    /// The stored pronunciation count of `token`.
    #[must_use]
    pub fn token_pronunciation_count(&self, token: u32) -> Option<u32> {
        self.read().token_pronunciation_count(token)
    }

    /// The `nth` stored pronunciation of `token`, for a system library item.
    #[must_use]
    pub fn token_nth_pronunciation(
        &self,
        token: u32,
        nth: usize,
    ) -> Option<crate::editor::runtime::TokenPronunciation> {
        self.read().token_nth_pronunciation(token, nth)
    }

    /// Lends the stored words of the `nth` pronunciation of a `USER_FILE` item to `read`.
    /// Returns `None` when the item or the pronunciation does not exist.
    pub fn with_user_nth_pronunciation_words<R>(
        &self,
        token: u32,
        nth: usize,
        read: impl FnOnce(usize, Option<&[u8]>) -> R,
    ) -> Option<R> {
        self.read()
            .with_user_nth_pronunciation_words(token, nth, read)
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

    /// The normal choose of a published `row` on this instance: the pin's
    /// `validate_constraint`, `add_constraint(m_begin, m_end, token)` and
    /// `validate_constraint` (074a2219 `pinyin.cpp:2577-2590`,
    /// `zhuyin.cpp:1646-1666`). The row may come from another instance:
    /// the pin never checks which instance published it, and reads its
    /// bounds against this instance's matrix.
    ///
    /// `add_constraint` refuses an end past the store, which validation
    /// sized to the matrix (`phonetic_lookup.cpp:64-65`): that is
    /// [`Selection::Refused`], with both validations run. Otherwise the
    /// bounds map onto this parse's store coordinates, the caller choosing
    /// the transformed seams its facade can populate. A bound inside a key
    /// names a matrix column no key fills, so the forcing does not survive
    /// the second validation.
    /// The columns are the pin's own (`parse_matrix`), divided and resplit
    /// keys included.
    /// The caller's choose offset takes no part.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the engine's selection.
    #[cfg(any(test, feature = "unstable-abi"))]
    pub fn select_published(&mut self, row: &PublishedRow) -> Result<Selection, EngineError> {
        self.bind().select_published(row)
    }

    /// Builds one bound mapper for a publication pass. It owns the base
    /// key images, so every candidate reuses the same allocation.
    /// The original-coordinate bound a published row carries for the
    /// session position `offset`, the inverse of the mapping
    /// `Self::select_published` applies: a key's column maps to its
    /// original start, a key's text end to its original end, and a
    /// position inside a key, such as a divided or resplit column
    /// (`phonetic_key_matrix.cpp:150-200`), to the same distance into the
    /// key's original span.
    pub fn publication_bound_mapper(&mut self) -> impl Fn(usize) -> usize + use<F> {
        let images = self.bind().abi_key_images();
        move |offset| {
            images
                .as_ref()
                .map_or(offset, |images| published_bound(images, offset))
        }
    }

    /// The pin's NBEST choose on this instance: its own results at `rank`
    /// (074a2219 `pinyin.cpp:2515-2520`). The caller checks
    /// [`Self::has_nbest_rank`] first. It cannot fail: the choose validates
    /// no constraint.
    pub fn select_nbest_rank(&mut self, rank: u8) -> Selection {
        self.bind().select_nbest_rank(rank)
    }

    /// Clears the constraint at `offset`, a column of the pin's constraint
    /// array as the last validation laid it out. An offset at or past that
    /// array's length refuses (`phonetic_lookup.cpp:88-90`). Any other
    /// offset maps through that validation's keys to session coordinates.
    pub fn clear_abi_constraint(&mut self, offset: usize) -> bool {
        self.bind().clear_abi_constraint(offset)
    }

    /// A choose that validates and writes no forcing: the pin's two
    /// `validate_constraint` calls around a refused or absent write.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from constraint validation.
    pub fn refuse_selection(&mut self) -> Result<Selection, EngineError> {
        self.bind().refuse_selection()
    }

    /// Validates a tokenless choice against the receiving instance's parse.
    ///
    /// # Errors
    /// Returns a lookup error from constraint validation.
    pub fn choose_tokenless(&mut self) -> Result<(), EngineError> {
        self.bind().choose_tokenless()
    }

    /// The full reset — `pinyin_reset`/`zhuyin_reset`'s law: the parse
    /// path, the phrase result, and the whole session (input, selection
    /// record, n-best rows, constraint store) all go.
    pub fn full_reset(&mut self) {
        self.bind().full_reset()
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
    pub fn lookup_offset(&self, cursor: usize) -> Result<usize, EngineError> {
        self.read().lookup_offset(cursor)
    }

    /// The word-level left-move law in the instance's active parse mode —
    /// [`Self::lookup_offset`]'s mode dispatch applied to the engine's
    /// `left_word_offset` law.
    ///
    /// # Errors
    ///
    /// Forwards [`EngineError`] where the pin aborts.
    pub fn left_offset(&self, offset: usize) -> Result<usize, EngineError> {
        self.read().left_offset(offset)
    }

    /// The word-level right-move law in the instance's active parse mode.
    /// `Ok(None)` is the pin's one graceful false: no key starts at the
    /// (zero-run-skipped) position.
    ///
    /// # Errors
    ///
    /// Forwards [`EngineError`] where the pin aborts.
    pub fn right_offset(&self, offset: usize) -> Result<Option<usize>, EngineError> {
        self.read().right_offset(offset)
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
    pub fn pin_parsed_len(&self) -> usize {
        self.read().pin_parsed_len()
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
        offset: usize,
    ) -> Result<CharacterOffset, EngineError> {
        self.read().character_offset(phrase, offset, F::LAW)
    }

    /// Packed key and raw rest for the two ABI accessor laws.
    ///
    /// # Errors
    /// Returns the pin's zhuyin zero-column assertion as an error.
    #[cfg(any(test, feature = "unstable-abi"))]
    pub fn abi_key_at(&self, offset: usize) -> Result<Option<AbiItem>, EngineError> {
        self.read().abi_key_at(offset, F::LAW)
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
    pub fn abi_candidate_offset(&self, offset: usize) -> Result<usize, CursorFault> {
        self.read().abi_candidate_offset(offset, F::LAW)
    }

    /// Facade-specific left movement, retaining zhuyin.cpp:2019's typo.
    ///
    /// # Errors
    /// Returns the pin's zero-column assertion as an error.
    pub fn abi_left_offset(&self, offset: usize) -> Result<usize, EngineError> {
        self.read().abi_left_offset(offset, F::LAW)
    }

    /// The one-key full-pinyin probe — the `parse_full_pinyin` law. The
    /// two facades' pins differ in exactly one bit, which
    /// [`PinyinCorrections`] names. `None` is upstream's `false`.
    #[must_use]
    pub fn parse_one_full_pinyin(
        &self,
        text: &str,
        corrections: PinyinCorrections,
    ) -> Option<ChewingKey> {
        self.read().parse_one_full_pinyin(text, corrections)
    }

    /// Parses one chewing key with the live scheme and the facade's correction options.
    #[must_use]
    pub fn parse_one_chewing(
        &self,
        text: &str,
        corrections: ChewingCorrections,
    ) -> Option<ChewingKey> {
        self.read().parse_one_chewing(text, corrections)
    }

    /// The chewing batch parse with the facade's [`ChewingCorrections`].
    ///
    /// Returns the original-input bytes consumed, 0 on failure or empty
    /// input.
    #[must_use]
    pub fn parse_chewing_more(&mut self, text: &str, corrections: ChewingCorrections) -> usize {
        self.bind().parse_chewing_more(text, corrections)
    }

    /// Whether the session holds a composition.
    #[must_use]
    pub fn is_composing(&self) -> bool {
        self.read().is_composing()
    }

    /// Whether the last guess sorted without the sentence candidate
    /// (`SORT_WITHOUT_SENTENCE_CANDIDATE`, `pinyin.h:56`).
    #[must_use]
    pub fn sorts_without_sentence_candidate(&self) -> bool {
        self.read().sorts_without_sentence_candidate()
    }

    /// Hands the decoded phrases of n-best row `index` to `read`, while a lookup is
    /// active; `None` when the row does not exist. Each token resolves through the live
    /// phrase index now, as the pin's `convert_to_utf8` does when the caller reads the
    /// sentence (`src/lookup/lookup.cpp:37-48` at 074a2219).
    #[cfg(any(test, feature = "unstable-abi"))]
    pub fn with_sentence_phrases<R>(
        &self,
        index: u8,
        read: impl FnOnce(&mut dyn Iterator<Item = crate::marshal::SentencePhrase>) -> R,
    ) -> Option<R> {
        let view = self.read();
        let mut phrases = view.sentence_phrases(index)?;
        Some(read(&mut phrases))
    }

    /// Bytes of raw input the most recent parse call consumed (`m_parsed_len`).
    #[must_use]
    pub const fn parsed_len(&self) -> usize {
        self.instance.state.parsed_len
    }

    /// The symbols of the zhuyin keyboard that `key` can start.
    #[must_use]
    pub fn in_keyboard(&self, key: u8) -> Vec<&'static str> {
        self.read().in_keyboard(key)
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

    /// The one-key double-pinyin probe — pinyin-facade-only, over the
    /// live double scheme and the raw option word. `None` is upstream's
    /// `false`.
    #[must_use]
    pub fn parse_one_double_pinyin(&self, text: &str) -> Option<ChewingKey> {
        self.read().parse_one_double_pinyin(text)
    }

    /// The pinyin full-pinyin batch parse. Its parse-time matrix applies
    /// resplit, inner split and fuzzy expansion (`pinyin.cpp:1514-1520`
    /// at 074a2219).
    ///
    /// Returns the original-input bytes consumed, 0 on failure or empty
    /// input.
    #[must_use]
    pub fn parse_full_more(&mut self, text: &str) -> usize {
        // The plain full-pinyin auxiliary text renders the keys of this parse.
        self.instance.state.parse_options = self.context.options;
        self.bind().parse_full_more(text)
    }

    /// The double-pinyin batch parse, for the pinyin facade only (libzhuyin
    /// has no double-pinyin surface): parse through the live scheme under the
    /// full option word, with the session under that same word, then drive
    /// the decoder with the exact segments.
    ///
    /// Returns the original-input bytes consumed, 0 on failure or empty
    /// input.
    #[must_use]
    pub fn parse_double_more(&mut self, text: &str) -> usize {
        self.bind().parse_double_more(text)
    }

    /// Starts a libpinyin candidate guess: stores `sort_option` when the parse matrix
    /// holds a key. Returns whether the guess can look up, which needs a key and a
    /// composition.
    pub fn begin_candidate_guess(&mut self, sort_option: u32) -> bool {
        self.bind().begin_pinyin_candidate_guess(sort_option)
    }

    /// The libpinyin candidate lookup at `normalized`, the caller's offset after
    /// `Self::abi_candidate_offset`.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the engine's lookup.
    pub fn lookup_candidates(&mut self, normalized: usize) -> Result<CandidateLookup, EngineError> {
        self.bind().lookup_pinyin_candidates(normalized)
    }

    /// The punctuations of each prediction prefix token as C string bytes, in prefix
    /// order then table order, keeping the first of equal strings
    /// (`pinyin.cpp:2468-2494` at 074a2219). The pin's `g_strv_contains` compares C
    /// strings with `g_str_equal`; `phrase_text_bytes` is that string, so equal bytes
    /// are the test.
    #[must_use]
    pub fn prefix_punctuations(&self) -> Vec<Vec<u8>> {
        self.read().prefix_punctuations()
    }

    /// Empties the prediction prefixes (`m_prefixes`).
    pub fn clear_candidate_prefixes(&mut self) {
        self.bind().clear_candidate_prefixes()
    }

    /// Runs `pinyin_guess_predicted_candidates` (`pinyin.cpp:2411-2451`) after the
    /// caller freed its previous rows: stores the prefix tokens, then calls `publish`
    /// for each predicted row in its final order.
    /// Returns false, with no row published, for a missing prefix or a prefix that
    /// resolves to no token.
    ///
    /// # Errors
    ///
    /// Returns [`PredictionFault`] when the gram walk refuses. No row is published.
    ///
    /// # Aborts
    ///
    /// Aborts where the pin asserts: more than four tokens for one prefix suffix, the
    /// gram faults of the walk, and a bigram row ranked under a zero unigram total.
    pub fn guess_predicted(
        &mut self,
        prefix: Option<&PhraseText>,
        publish: impl FnMut(PredictedRow<'_>),
    ) -> Result<bool, PredictionFault> {
        // `table.conf`'s lambda, as the pin's `gfloat` scan reads it (`table_info.cpp:220`).
        let lambda = self.context.runtime.table_conf().lambda_f32();
        self.bind().guess_predicted(prefix, lambda, publish)
    }

    /// The text of `pinyin_get_full_pinyin_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3381-3438`). `None` is an empty key matrix.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts.
    #[must_use]
    pub fn full_pinyin_aux_text(&self, cursor: usize) -> Option<AuxText> {
        self.read()
            .full_pinyin_aux_text(cursor, self.instance.state.parse_options)
    }

    /// The text of `pinyin_get_double_pinyin_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3441-3515`). `None` is an empty key matrix.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts. A split beyond the
    /// two bytes of a double-pinyin syllable also aborts.
    #[must_use]
    pub fn double_pinyin_aux_text(&self, cursor: usize) -> Option<AuxText> {
        self.read().double_pinyin_aux_text(cursor)
    }

    /// The text of `pinyin_get_chewing_auxiliary_text` for `cursor`
    /// (`pinyin.cpp:3518-3576`). `None` is an empty key matrix.
    ///
    /// # Aborts
    ///
    /// A cursor walk that requires a key in an empty column aborts.
    #[must_use]
    pub fn chewing_aux_text(&self, cursor: usize) -> Option<AuxText> {
        self.read().chewing_aux_text(cursor)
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

    /// `pinyin_choose_candidate`'s addon promotion (`Context::promote_addon`).
    pub fn promote_addon(&mut self, addon_token: u32) -> Option<PhraseToken> {
        self.context.promote_addon(self.instance, addon_token)
    }

    /// The training of `pinyin_choose_predicted_candidate` (`Context::choose_predicted`).
    ///
    /// # Errors
    ///
    /// Returns [`UserStoreError`] from the bigram row's store update.
    pub fn choose_predicted(
        &mut self,
        token: u32,
        source: PredictedSource,
    ) -> Result<bool, UserStoreError> {
        self.context.choose_predicted(self.instance, token, source)
    }
}

impl Session<'_, Zhuyin> {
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

    /// The zhuyin full-pinyin batch parse. Its parse-time matrix applies
    /// fuzzy expansion after the fill (`zhuyin.cpp:1036-1038` at 074a2219).
    ///
    /// Returns the original-input bytes consumed, 0 on failure or empty
    /// input.
    #[must_use]
    pub fn parse_full_more(&mut self, text: &str) -> usize {
        self.bind().parse_full_more_zhuyin(text)
    }

    /// Whether the libzhuyin parse matrix holds a key.
    #[must_use]
    pub fn matrix_has_keys(&self) -> bool {
        self.read().zhuyin_matrix_has_keys()
    }

    /// The original zhuyin offset of the session offset `offset`, or `None` when the
    /// active parse is not a zhuyin keyboard parse.
    #[must_use]
    pub fn original_offset(&self, offset: usize) -> Option<usize> {
        self.read().zhuyin_original_offset(offset)
    }

    /// The libzhuyin candidate lookup at `normalized`, the caller's offset after
    /// `Self::abi_candidate_offset`, after the cursor or before it.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] from the engine's lookup.
    pub fn lookup_candidates(
        &mut self,
        normalized: usize,
        before_cursor: bool,
    ) -> Result<CandidateLookup, EngineError> {
        self.bind()
            .lookup_zhuyin_candidates(normalized, before_cursor)
    }
}
