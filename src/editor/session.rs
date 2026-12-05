//! One operation's borrow of a context and an instance.

use crate::dictionary::user::UserStoreError;
use crate::dictionary::vocab::{PhraseText, PhraseToken};
use crate::editor::candidates::{CandidateKey, CandidateRewrite, Candidates};
use crate::editor::choose::{PinyinChoice, PinyinChosen, ZhuyinChoice};
use crate::editor::context::Context;
use crate::editor::cursor::KeySpan;
use crate::editor::engine::{CharacterOffset, RowText, Selection};
use crate::editor::error::{
    CandidatesError, CharacterOffsetError, ChooseError, ChoosePredictedError, GuessError,
    ParseError, RememberError, RemoveError, SegmentError, TrainError,
};
use crate::editor::flavor::Flavor;
use crate::editor::flavor::{
    Pinyin, PinyinCandidateKind, PinyinInputMode, Zhuyin, ZhuyinCandidateKind, ZhuyinInputMode,
};
use crate::editor::instance::PublishedRow;
use crate::editor::instance::{Instance, InstanceMut, InstanceRead};
use crate::editor::predict::{PredictError, PredictedSource};
use crate::editor::sort_options::SortOptions;
use crate::input::corrections::{ChewingCorrections, PinyinCorrections};
use crate::input::parser::PhoneticKey;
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
    pub(crate) fn clear_candidates(&mut self) {
        self.instance.candidates.clear();
    }

    /// Appends the phrase-table tokens stored for `phrase` to `out`, in library order.
    pub fn phrase_tokens(&self, phrase: &PhraseText, out: &mut impl Extend<PhraseToken>) {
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
        token: PhraseToken,
        out: &mut impl Extend<u8>,
    ) -> Option<crate::editor::runtime::TokenPhraseInfo> {
        self.read().token_phrase(token, out)
    }

    /// The stored pronunciation count of `token`.
    #[must_use]
    pub fn token_pronunciation_count(&self, token: PhraseToken) -> Option<u32> {
        self.read().token_pronunciation_count(token)
    }

    /// Reads the `nth` stored pronunciation of `token`. Appends its packed key words
    /// to `out`, for an item that has the reading. Returns `None` when no item answers.
    pub fn token_nth_pronunciation(
        &self,
        token: PhraseToken,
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
    pub fn phrase_token(&self, index: usize) -> Option<PhraseToken> {
        self.read().phrase_token(index)
    }

    /// Whether [`Self::train`] of the sentence row `index` gets past the pin's training
    /// asserts that the composition decides: `false` where the call would panic at the
    /// index past the results (`pinyin.cpp:2684`), at a forced phrase that differs from
    /// the decoded one (`phonetic_lookup.h:868`) or at a span outside the matrix
    /// (`phonetic_key_matrix.cpp:661-664`).
    ///
    /// The check reads the composition, not the user store, so it says nothing of the
    /// stored-data panics that [`Self::train`] lists. It errs on the side of the panic in
    /// one case: where the store refuses a step with
    /// [`TrainError::PartialBigram`] before the walk reaches a stale span, the call
    /// returns that error, and this answers `false`. A context with no user directory
    /// trains nothing, so the check answers `true` there.
    ///
    /// [`Self::has_nbest_rank`] answers the index condition alone, which
    /// [`Self::sentence_phrases`] shares. Reads only: the store is neither trained nor
    /// marked modified.
    #[must_use]
    pub fn can_train(&self, index: u8) -> bool {
        !self.read().train_aborts(index)
    }

    /// Whether the constraints are free of a continuation that a choose without a token
    /// left behind. While they are not, a later clear can find the continuation without
    /// its first phrase and panic, as the pin asserts (`phonetic_lookup.cpp:88-105`):
    /// [`Session::<Pinyin>::choose_candidate`](Session::choose_candidate) and
    /// [`Self::clear_constraint`] can reach that clear.
    ///
    /// The check is conservative: it answers `false` from such a choose until later
    /// choices write over the whole continuation, a guess validates the constraints
    /// against an input too short to hold any of it, or [`Self::full_reset`] clears the
    /// constraints, whether or not a clear would reach the assert. On `false`,
    /// [`Self::full_reset`] makes it `true`. Only a libpinyin choose of a row with no
    /// token makes the continuation, so a [`Zhuyin`] session always answers `true`.
    #[must_use]
    pub fn constraints_intact(&self) -> bool {
        self.read().constraints_intact()
    }

    /// The default facade item's live unigram. Missing sub-indices and slots
    /// answer `None` (074a2219 `phrase_index.h:646-652`, `pinyin.cpp:2821-2834`).
    #[must_use]
    pub fn token_unigram_frequency(&self, token: PhraseToken) -> Option<u64> {
        self.read().token_unigram_frequency(token)
    }

    /// Segments `text` into phrases (`pinyin_phrase_segment`). Text that holds a NUL is
    /// segmented over its stored words. Returns the pin's answer.
    ///
    /// # Errors
    ///
    /// Returns [`SegmentError`] when a bigram row cannot be read as the pin reads it.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a bigram value shorter than its total
    /// (`memory_chunk.h:390`), or a Kyoto Cabinet read that fails after its size check
    /// (`ngram_kyotodb.cpp:138-139`).
    pub fn segment_phrases(&mut self, text: &PhraseText) -> Result<bool, SegmentError> {
        self.bind()
            .segment_phrases(text)
            .map_err(SegmentError::from_engine)
    }
    /// Clears the constraint at `offset`, a column of the pin's constraint
    /// array as the last validation laid it out. An offset at or past that
    /// array's length refuses (`phonetic_lookup.cpp:88-90`). Any other
    /// offset maps through that validation's keys to session coordinates.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a clear that finds a continuation without its first
    /// phrase (`phonetic_lookup.cpp:88-105`). Only a continuation that a choose without a
    /// token left behind can lose its first phrase, so the call does not panic while
    /// [`Self::constraints_intact`] answers `true`.
    pub fn clear_constraint(&mut self, offset: Column) -> bool {
        self.bind().clear_constraint(offset.get())
    }

    /// The full reset — `pinyin_reset`/`zhuyin_reset`'s law: the parse
    /// path, the phrase result, the whole session (input, selection
    /// record, n-best rows, constraint store) and the candidates all go
    /// (`pinyin.cpp:2693-2704`, `zhuyin.cpp:1718-1729`).
    pub fn full_reset(&mut self) {
        self.bind().full_reset();
        self.instance.candidates.clear();
    }

    /// The lookup column of the cursor position `cursor` in the instance's active parse
    /// mode (`pinyin_get_pinyin_offset`, `pinyin.cpp:3008-3028`).
    ///
    /// Plain full pinyin walks the session's own scan matrix; the
    /// index-parsed schemes walk the index parse's key spans over the
    /// stored original input; double pinyin and zhuyin hold no zero-key
    /// columns and step the parse's key spans in original coordinates.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a parse that consumed bytes and placed no key,
    /// with a cursor past the start (`phonetic_key_matrix.h:103`), and a result that
    /// follows a lone zero key (`pinyin.cpp:3025`, `zhuyin.cpp:1453`).
    ///
    /// [`Self::parsed_input_length`], [`Self::column_count`] and [`Self::column_keys`]
    /// answer both before the call. The result is where the pin's walk stops: from
    /// `min(cursor, parsed_input_length)` back to the nearest column that holds a key, or
    /// to column 0, then back over any run of columns before it that each hold a lone
    /// zero key, without moving onto column 0.
    #[must_use]
    pub fn lookup_offset(&self, cursor: InputPos) -> Column {
        let view = self.read();
        assert!(
            view.pin_matrix_columns() != 0 || cursor.get().min(view.pin_parsed_len()) == 0,
            "the pin asserts at phonetic_key_matrix.h:103"
        );
        Column::new(view.lookup_offset(cursor.get()))
    }

    /// The column of the key to the left of `offset` (`pinyin_get_left_pinyin_offset`,
    /// `pinyin.cpp:3029-3059`; `zhuyin_get_left_zhuyin_offset`, which keeps the pin's
    /// `zhuyin.cpp:2019` typo).
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an offset past the matrix
    /// (`phonetic_key_matrix.h:103`), or an offset or a result that follows a lone zero
    /// key (`pinyin.cpp:3035`, `:3057`, `zhuyin.cpp:1453`).
    ///
    /// [`Self::column_count`] and [`Self::column_keys`] answer these before the call.
    /// The result is where the pin's walk stops: from `offset - 1`, or 0, back to the
    /// nearest column that holds a key whose `end` is `offset`, or to column 0; under the
    /// libpinyin law, then back over any run of columns before it that each hold a lone
    /// zero key, without moving onto column 0.
    #[must_use]
    pub fn left_offset(&self, offset: Column) -> Column {
        let view = self.read();
        // `_check_offset` reads column `offset - 1` first.
        assert!(
            offset.get() == 0 || offset.get() - 1 < view.pin_matrix_columns(),
            "the pin asserts at phonetic_key_matrix.h:103"
        );
        Column::new(view.abi_left_offset(offset.get(), F::LAW))
    }

    /// The column after the key that starts at `offset` (`pinyin_get_right_pinyin_offset`,
    /// `pinyin.cpp:3061-3094`). `None` is the pin's one graceful false: no key starts at
    /// the position, after its run of zero keys.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an offset past the matrix
    /// (`phonetic_key_matrix.h:103`), or an offset or a result that follows a lone zero
    /// key (`pinyin.cpp:3067`, `:3092`, `zhuyin.cpp:1453`).
    ///
    /// [`Self::column_count`] and [`Self::column_keys`] answer these before the call.
    /// The result is where the pin's walk stops: from `offset` forward over any run of
    /// columns before the last that each hold a lone zero key, to a column whose first
    /// key's `end` is the result, or to an empty column, which is `None`.
    #[must_use]
    pub fn right_offset(&self, offset: Column) -> Option<Column> {
        let view = self.read();
        assert!(
            offset.get() < view.pin_matrix_columns(),
            "the pin asserts at phonetic_key_matrix.h:103"
        );
        view.right_offset(offset.get()).map(Column::new)
    }

    /// Whether the active parse placed a key in a non-empty input — the
    /// pin's non-empty matrix (`fill_matrix`, `phonetic_key_matrix.cpp:34-38`),
    /// answered without copying the keys.
    #[must_use]
    pub(crate) fn mode_has_keys(&self) -> bool {
        self.read().mode_has_keys()
    }

    /// The number of columns of the key matrix of the active parse: the parsed input
    /// length plus one reserved column, or 0 when the parse placed no key
    /// (`phonetic_key_matrix.cpp:34-48`). Columns are numbered from 0, in the
    /// coordinates of the active parse's own input.
    ///
    /// The offset and lookup methods panic where the pin reads a column at or past this
    /// count (`phonetic_key_matrix.h:103`). With [`Self::column_keys`] a caller can check
    /// each such condition before the call.
    #[must_use]
    pub fn column_count(&self) -> usize {
        self.read().pin_matrix_columns()
    }

    /// Every key of the key matrix's column `column`, in the matrix's order: the keys
    /// that start at the column, then the zero key, which a consumed `'` separator and the
    /// reserved last column hold. Empty for an empty column and for a column at or past
    /// [`Self::column_count`]. Reads only, and never panics.
    ///
    /// The conditions of the offset, lookup and auxiliary-text methods are tests on these
    /// keys:
    ///
    /// - A column *follows a lone zero key* when the column before it holds exactly one
    ///   key and that key is the zero key, [`PhoneticKey::default()`]. Column 0 follows
    ///   none.
    /// - A *toned initial-only key* is a key with a zero middle and final and a non-zero
    ///   tone; the sentence and candidate lookups panic where a searched path starts with
    ///   one (`pinyin_phrase3.h:152`). No such key in any column rules that out.
    /// - The span of the key that holds a cursor is the [`KeySpan`] whose `begin` and
    ///   `end` enclose it.
    #[must_use]
    pub fn column_keys(&self, column: Column) -> impl ExactSizeIterator<Item = KeySpan> {
        self.read().column_keys(column.get()).into_iter()
    }

    /// The number of characters of `phrase` that the keys before the column `offset`
    /// pronounce (`pinyin_get_character_offset`, `pinyin.cpp:3193-3241`;
    /// `zhuyin_get_character_offset`).
    ///
    /// # Errors
    ///
    /// Returns [`CharacterOffsetError`] where the pin returns false.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an offset at or past the matrix size
    /// (`pinyin.cpp:3203`, `zhuyin.cpp:2158`), an offset that follows a lone zero key
    /// (`pinyin.cpp:3204`, `zhuyin.cpp:1453`), a walk that meets an empty column or a zero
    /// key that shares its column (`pinyin.cpp:3147`, `:3161`, `zhuyin.cpp:2110`), and a
    /// character with more than four tokens (`phrase_large_table3.h:95`).
    ///
    /// [`Self::column_count`] and [`Self::column_keys`] answer the first three before the
    /// call. The walk starts at column 0 and moves only to the `end` of a key, so it meets
    /// neither an empty column nor a shared zero key where column 0 and each column up to
    /// `offset` that a key ends at hold a key, and a column that holds the zero key holds
    /// no other. [`Self::phrase_tokens`] lists the tokens of each character.
    pub fn character_offset(
        &self,
        phrase: &crate::dictionary::vocab::PhraseText,
        offset: Column,
    ) -> Result<usize, CharacterOffsetError> {
        match self.read().character_offset(phrase, offset.get(), F::LAW) {
            CharacterOffset::Found(count) => Ok(count),
            CharacterOffset::NoPath => Err(CharacterOffsetError::NoPath),
            CharacterOffset::Refused => Err(CharacterOffsetError::Refused),
        }
    }

    /// The first key of the column `offset` and the bytes of the input that it covers, as
    /// the pin's key getter reads it. `None` is a column with no key, and the reserved
    /// last column or a column past it (`pinyin.cpp:2927`, `zhuyin.cpp:1892`), although
    /// [`Self::column_keys`] lists the reserved column's zero key. Under the libpinyin law,
    /// a column whose only key is the zero key of a consumed `'` separator answers from
    /// the next column that holds another key, or with the reserved column's zero key when
    /// none does (`pinyin.cpp:2903-2918`, `:2934`). Under the libzhuyin law it answers that
    /// zero key.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a read on an empty matrix
    /// (`phonetic_key_matrix.h:103`), and under the libzhuyin law a column that follows a
    /// lone zero key (`zhuyin.cpp:1453`).
    ///
    /// [`Self::column_count`] is 0 for an empty matrix, and [`Self::column_keys`] answers
    /// the second condition before the call.
    #[must_use]
    pub fn key_at(&self, offset: Column) -> Option<KeySpan> {
        let view = self.read();
        // `matrix.size() - 1` wraps on an empty matrix, and only the largest
        // offset is at or past it.
        assert!(
            offset.get() == usize::MAX || view.mode_has_keys(),
            "the pin asserts at phonetic_key_matrix.h:103"
        );
        view.abi_key_at(offset.get(), F::LAW).map(|item| KeySpan {
            key: PhoneticKey::from_packed(item.packed),
            begin: InputPos::new(item.begin),
            end: InputPos::new(item.end),
        })
    }

    /// Whether the session holds a composition.
    #[must_use]
    pub(crate) fn is_composing(&self) -> bool {
        self.read().is_composing()
    }

    /// The decoded phrases of n-best row `index`, while a lookup is active; `None` when
    /// the row does not exist. Each token resolves through the live
    /// phrase index now, as the pin's `convert_to_utf8` does when the caller reads the
    /// sentence (`src/lookup/lookup.cpp:37-48` at 074a2219).
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an index past the rows, with rows present
    /// (`pinyin.cpp:1474`). [`Self::has_nbest_rank`] answers it before the call: the
    /// call panics where `has_nbest_rank(index)` is `false` and `has_nbest_rank(0)` is
    /// `true`.
    #[must_use]
    pub fn sentence_phrases(
        &self,
        index: u8,
    ) -> Option<impl Iterator<Item = crate::marshal::SentencePhrase> + Clone + '_> {
        let view = self.read();
        let phrases = view.sentence_phrases(index);
        // With rows present, an index past them is `assert(index < results.size())`.
        assert!(
            phrases.is_some() || !view.has_nbest_rank(0),
            "the pin asserts at pinyin.cpp:1474"
        );
        phrases
    }

    /// Appends the symbols of the zhuyin keyboard that `key` can start to `out`.
    pub fn in_keyboard(&self, key: u8, out: &mut impl Extend<&'static str>) {
        self.read().in_keyboard(key, out);
    }

    /// Trains the sentence row `index` into the user store (`pinyin_train`).
    ///
    /// # Errors
    ///
    /// Returns [`TrainError`] when the user store refuses a step. The steps before it
    /// stay recorded.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an index past the results (`pinyin.cpp:2684`), a
    /// forced phrase that differs from the decoded one (`phonetic_lookup.h:868`), a span
    /// outside the matrix (`phonetic_key_matrix.cpp:661-664`), a predecessor value
    /// shorter than its total (`memory_chunk.h:390`), and the `set_freq` and store
    /// checks (`phonetic_lookup.h:903-904`).
    ///
    /// [`Self::can_train`] answers the first three before the call, and
    /// [`Self::has_nbest_rank`] the first alone. The last two concern stored data and the
    /// store's own writes, as the [module documentation](crate::editor#panics-and-aborts)
    /// describes.
    pub fn train(&mut self, index: u8) -> Result<bool, TrainError> {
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
    /// - [`PinyinInputMode::Zhuyin`]: the context's zhuyin scheme with the zhuyin
    ///   corrections masked.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError::InputTooLong`] for keys longer than the segment graph can
    /// hold. The parse of the instance is then empty.
    pub fn parse(&mut self, mode: PinyinInputMode, keys: &[u8]) -> Result<usize, ParseError> {
        let text = crate::editor::parse::utf8_prefix(keys);
        match mode {
            PinyinInputMode::FullPinyin => {
                // The plain full-pinyin auxiliary text renders the keys of this parse.
                self.instance.state.parse_options = self.context.options;
                self.bind().parse_full_more(text)
            }
            PinyinInputMode::DoublePinyin => self.bind().parse_double_more(text),
            PinyinInputMode::Zhuyin => self
                .bind()
                .parse_chewing_more(text, ChewingCorrections::Masked),
        }
    }

    /// The one-key full-pinyin probe (`pinyin_parse_full_pinyin`) under the context's
    /// option word. `None` is the pin's `false`. A key that is not UTF-8 parses as the
    /// empty key.
    ///
    /// # Panics
    ///
    /// Panics for a key that holds an apostrophe: the pin's `parse_one_key` asserts
    /// (`pinyin_parser2.cpp:170`).
    #[must_use]
    pub fn parse_one_full_pinyin(&self, key: &[u8]) -> Option<PhoneticKey> {
        assert!(
            !key.contains(&b'\''),
            "the pin asserts at pinyin_parser2.cpp:170"
        );
        self.read()
            .parse_one_full_pinyin(scalar_key(key), PinyinCorrections::FromOptions)
    }

    /// The one-key double-pinyin probe (`pinyin_parse_double_pinyin`), over the context's
    /// double scheme and the raw option word. `None` is the pin's `false`.
    #[must_use]
    pub fn parse_one_double_pinyin(&self, key: &[u8]) -> Option<PhoneticKey> {
        self.read().parse_one_double_pinyin(scalar_key(key))
    }

    /// The one-key chewing probe (`pinyin_parse_chewing`) with the context's zhuyin
    /// scheme and the zhuyin corrections masked. `None` is the pin's `false`.
    #[must_use]
    pub fn parse_one_zhuyin(&self, key: &[u8]) -> Option<PhoneticKey> {
        self.read()
            .parse_one_zhuyin(scalar_key(key), ChewingCorrections::Masked)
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
    /// Returns [`GuessError`] when a bigram row cannot be read as the pin reads it.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts in the lookup: a toned first initial-only key on a
    /// searched path (`pinyin_phrase3.h:152`), a gram shorter than its total
    /// (`memory_chunk.h:390`), a continued constraint whose head is gone
    /// (`phonetic_lookup.cpp:88-105`), and a Kyoto Cabinet read that fails after its size
    /// check (`ngram_kyotodb.cpp:138-139`).
    ///
    /// [`Self::column_keys`] rules out the first before the call: no column holds a toned
    /// initial-only key. While [`Self::constraints_intact`] answers `true`, the third
    /// cannot occur.
    pub fn guess_sentence(&mut self) -> Result<bool, GuessError> {
        let matrix_has_keys = self.mode_has_keys();
        self.bind()
            .guess_sentence_with_matrix(matrix_has_keys)
            .map_err(GuessError::from_engine)
    }

    // pinyin_guess_sentence_with_prefix, pinyin.cpp:1426-1442.
    /// Runs the sentence lookup seeded with the tokens that `prefix` resolves to, and
    /// stores those tokens as the prediction prefixes. `None` resolves to no token.
    ///
    /// # Errors
    ///
    /// Returns [`GuessError`] when a bigram row cannot be read as the pin reads it.
    ///
    /// # Panics
    ///
    /// Panics where [`Self::guess_sentence`] does, and where the pin's `_compute_prefixes`
    /// asserts: more than four tokens for one prefix suffix (`phrase_large_table3.h:95`).
    /// [`Self::phrase_tokens`] lists the tokens of each suffix of the prefix, for a prefix
    /// with no NUL.
    ///
    /// The check does not cover a prefix with a NUL in its text. [`Self::phrase_tokens`]
    /// searches the full stored words, while the call reads the prefix as a C string and
    /// looks up only the words before the NUL. A caller rejects such a prefix before it
    /// uses the check.
    pub fn guess_sentence_with_prefix(
        &mut self,
        prefix: Option<&PhraseText>,
    ) -> Result<bool, GuessError> {
        let matrix_has_keys = self.mode_has_keys();
        self.bind()
            .guess_sentence_with_prefix(prefix, matrix_has_keys)
            .map_err(GuessError::from_engine)
    }

    /// Runs `pinyin_guess_candidates`: removes the candidates, then looks up the
    /// candidates at the caller's `offset` under `sort` and adds their rows. Each
    /// row has its span in the coordinates of `offset`.
    ///
    /// The offset can be one position past a run of `'` separators; the lookup then
    /// reads the first column of that run.
    ///
    /// Returns false, with no row, when the parse matrix holds no key or the instance
    /// holds no composition, and when the parse consumed no input and the lookup added
    /// no row. A parse that consumed input returns true, also with no row.
    ///
    /// # Errors
    ///
    /// Returns [`CandidatesError`]. The list is then empty.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an offset two or more past the reserved slot of
    /// the matrix (`phonetic_key_matrix.h:103`), a toned first initial-only key on a
    /// searched path (`pinyin_phrase3.h:152`), a gram shorter than its total
    /// (`memory_chunk.h:390`), a zero unigram total at a searched row
    /// (`pinyin.cpp:1859`), and a Kyoto Cabinet read that fails after its size check
    /// (`ngram_kyotodb.cpp:138-139`).
    ///
    /// Three of these have checks before the call: an `offset` at most
    /// [`Self::column_count`] rules out the first, no toned initial-only key in
    /// [`Self::column_keys`] the second, and a nonzero
    /// [`Context::unigram_total`](crate::editor::Context::unigram_total) the fourth.
    ///
    /// # Aborts
    ///
    /// Aborts where the pin calls `abort()`: a suggestion index key past sixteen
    /// syllables (`chewing_large_table2_bdb.cpp:282`).
    pub fn guess_candidates(
        &mut self,
        offset: Column,
        sort: SortOptions,
    ) -> Result<bool, CandidatesError> {
        // The pin frees the candidates before any check (`pinyin.cpp:2193`), so every
        // `false` below leaves an empty list.
        self.clear_candidates();
        // The pin answers `false` for a matrix without a step before it stores the sort
        // word (`pinyin.cpp:2195-2198`); a keyless parse is such a matrix.
        // The whole sort word (`docs/design/conversion.md#sort`), re-stored per call exactly as the pin's
        // `instance->m_sort_option = sort_option` (`pinyin.cpp:2203`) — the engine's sort
        // keys, the LONGER gate and the LONGER row of the candidates are all functions of
        // it. The lookup below searches the live dictionary on every call and applies the
        // over-long-index gate, which the pin reaches only inside
        // `_prepend_longer_candidates` (`pinyin.cpp:2292-2293`).
        if !self.begin_candidate_guess(sort.bits()) {
            return Ok(false);
        }
        // `_check_offset` reads the column before the offset, unasserted
        // (`pinyin.cpp:2226`), and `get_column_size` asserts past the matrix
        // (`phonetic_key_matrix.h:103`; register row 66). The leading-separator refusal
        // keeps its silent `false`.
        self.lookup_candidates(offset)?;
        // The pin's empty-matrix early return (`pinyin.cpp:2193`): a parse that produced
        // no keys answers false, not an empty list. A non-empty parse with no candidates
        // (apostrophe-only runs, unmatchable tails) answers true with zero rows.
        Ok(!(self.instance.candidates.is_empty() && self.instance.state.parsed_len == 0))
    }

    /// Starts a libpinyin candidate guess: stores `sort_option` when the parse matrix
    /// holds a key. Returns whether the guess can look up, which needs a key and a
    /// composition.
    pub(crate) fn begin_candidate_guess(&mut self, sort_option: u32) -> bool {
        self.bind().begin_pinyin_candidate_guess(sort_option)
    }

    /// Runs the libpinyin candidate lookup at the caller's `offset` and adds its rows to
    /// the candidates. Each row has its span in the coordinates of `offset`.
    ///
    /// # Errors
    ///
    /// Returns [`CandidatesError`]. No row is added.
    ///
    /// # Panics
    ///
    /// Panics where [`Self::guess_candidates`] does.
    ///
    /// # Aborts
    ///
    /// Aborts where [`Self::guess_candidates`] does.
    pub(crate) fn lookup_candidates(&mut self, offset: Column) -> Result<(), CandidatesError> {
        let normalized = self
            .read()
            .candidate_lookup_column(offset.get(), crate::editor::engine::Law::Pinyin);
        let (mut view, candidates) = self
            .instance
            .bind_candidates(&self.context.runtime, self.context.live());
        view.publish_pinyin_candidates(offset.get(), normalized, candidates)
            .map_err(CandidatesError::from_engine)
    }

    /// Runs `pinyin_guess_predicted_candidates` (`pinyin.cpp:2411-2451`): removes the
    /// candidates, stores the prefix tokens, then adds each predicted row in its final
    /// order. Returns false, with no row, for a missing prefix or a prefix that resolves
    /// to no token.
    ///
    /// # Errors
    ///
    /// Returns [`PredictError`] when the gram walk refuses. No row is added.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: more than four tokens for one suffix of the prefix
    /// (`phrase_large_table3.h:95`), a gram shorter than its total or one with no whole
    /// item and a total left over (`memory_chunk.h:390`, `ngram.cpp:70`), and a bigram
    /// row ranked under a zero unigram total (`pinyin.cpp:1859`).
    ///
    /// [`Self::phrase_tokens`] lists the tokens of each suffix before the call, for a
    /// prefix with no NUL, and
    /// [`Context::unigram_total`](crate::editor::Context::unigram_total) answers the
    /// total.
    ///
    /// The check does not cover a prefix with a NUL in its text. [`Self::phrase_tokens`]
    /// searches the full stored words, while the call reads the prefix as a C string and
    /// looks up only the words before the NUL. A caller rejects such a prefix before it
    /// uses the check.
    pub fn guess_predicted(&mut self, prefix: Option<&PhraseText>) -> Result<bool, PredictError> {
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
    /// Returns [`PredictError`] when the gram walk refuses. No row is added.
    ///
    /// # Panics
    ///
    /// Panics where [`Self::guess_predicted`] does. The checks that it names answer the
    /// same conditions before the call, for a prefix with no NUL: a caller rejects a
    /// prefix with a NUL in its text before it uses them.
    pub fn guess_predicted_with_punctuations(
        &mut self,
        prefix: Option<&PhraseText>,
    ) -> Result<bool, PredictError> {
        self.guess_predicted(prefix)?;
        // The pin walks `m_prefixes` as the prediction left it (`pinyin.cpp:2463`).
        let (view, candidates) = self
            .instance
            .bind_candidates(&self.context.runtime, self.context.live());
        view.publish_punctuations(candidates);
        Ok(true)
    }

    /// Whether the last candidate guess sorted without the sentence candidate: the
    /// `sort` of [`Self::guess_candidates`] held
    /// [`SortOptions::WITHOUT_SENTENCE_CANDIDATE`] (`pinyin.h:56`). The options stay until
    /// the next guess that finds a key. While this is `true`, [`Self::choose_candidate`] trains only
    /// the unigram of a row that is not a sentence or predicted row, and panics unless
    /// its `offset` is 0 (`pinyin.cpp:2566`).
    #[must_use]
    pub fn sorts_without_sentence_candidate(&self) -> bool {
        self.read().sorts_without_sentence_candidate()
    }

    /// Whether choosing the sentence row of rank `rank`, a
    /// [`PinyinCandidateKind::NbestMatch`] row whose key holds that `nbest_index`, gets
    /// past the asserts of [`Self::choose_candidate`] for that row: the results hold row
    /// 0 and row `rank` (`pinyin.cpp:2517-2518`), every phrase where row `rank` differs
    /// from row 0 fits the constraint array (`phonetic_lookup.cpp:203`), and no write of
    /// those phrases clears a constraint continuation whose first phrase is gone
    /// (`phonetic_lookup.cpp:88-105`). The row can come from a list that an earlier guess
    /// published: the choose reads only its rank, against this instance's results.
    ///
    /// Only a choose without a token leaves such a continuation behind, and
    /// [`Self::constraints_intact`] answers `false` while one exists. The check then runs
    /// the choose's writes in order on a copy of the constraint array, so it still
    /// answers `true` for every choose of the row that succeeds.
    /// [`Self::has_nbest_rank`] answers the first condition alone. Reads only.
    #[must_use]
    pub fn can_choose_nbest(&self, rank: u8) -> bool {
        !self.read().nbest_choose_aborts(rank)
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
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a predicted row (`pinyin.cpp:2507`), an n-best row
    /// past the results (`:2517-2518`), a row at an offset other than the start after a
    /// guess that sorted without the sentence candidate (`:2566`), a difference from the
    /// best sentence that the constraints refuse (`phonetic_lookup.cpp:203`), and a
    /// constraint write that finds a continuation without its first phrase
    /// (`phonetic_lookup.cpp:88-105`).
    ///
    /// The kind is the caller's own argument. [`Self::can_choose_nbest`] answers the
    /// n-best conditions before the call, and [`Self::has_nbest_rank`] the first of them
    /// alone. [`Self::sorts_without_sentence_candidate`] answers the offset condition.
    /// While [`Self::constraints_intact`] answers `true`, no write finds such a
    /// continuation.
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

    #[expect(clippy::panic_in_result_fn, reason = "the pin asserts here")]
    fn choose_row(
        &mut self,
        offset: Column,
        key: CandidateKey,
        kind: PinyinCandidateKind,
        rewrite: &mut Option<CandidateRewrite<Pinyin>>,
    ) -> Result<PinyinChoice, ChooseError> {
        assert!(
            !matches!(
                kind,
                PinyinCandidateKind::PredictedBigram | PinyinCandidateKind::PredictedPrefix
            ),
            "the pin asserts at pinyin.cpp:2507"
        );
        match kind {
            // The pin asserts that the row is not a predicted bigram or prefix row
            // (`pinyin.cpp:2507`): those go to `pinyin_choose_predicted_candidate`.
            PinyinCandidateKind::PredictedBigram | PinyinCandidateKind::PredictedPrefix => {}
            PinyinCandidateKind::NbestMatch => {
                // `check_result(results.get_result(0, best))` and
                // `check_result(results.get_result(m_nbest_index, other))`
                // (`pinyin.cpp:2517-2518`): both are `assert`s.
                assert!(
                    self.read().has_nbest_rank(key.nbest_index),
                    "the pin asserts at pinyin.cpp:2517-2518"
                );
                self.bind().select_nbest_rank(key.nbest_index);
                return Ok(PinyinChoice::Sentence {
                    columns: self.read().pin_matrix_columns(),
                });
            }
            PinyinCandidateKind::Longer => {
                let token = key.token.ok_or(ChooseError::NoToken)?;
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
            // After the addon promotion above, which is in memory.
            assert!(
                offset == Column::new(0),
                "the pin asserts at pinyin.cpp:2566"
            );
            // The row's `m_token`, the null token for a predicted punctuation row:
            // library 0 is reserved and never loaded, so the add meets no sub-index and
            // the pin answers `true` (`phrase_index.h:628-635`).
            return Ok(PinyinChoice::Unigram(
                self.context.choose_unigram_leg(token.unwrap_or(0)),
            ));
        }
        let Some(token) = token else {
            self.bind()
                .choose_tokenless()
                .map_err(ChooseError::from_engine)?;
            return Ok(PinyinChoice::Span(0));
        };
        let (begin, end) = (key.begin.get() as u16, key.end.get() as u16);
        match self
            .bind()
            .select_published(&PublishedRow {
                begin,
                end,
                token,
                text,
            })
            .map_err(ChooseError::from_engine)?
        {
            // `add_constraint` refused the span: `len = 0` (`phonetic_lookup.cpp:64-65`).
            Selection::Refused => Ok(PinyinChoice::Span(0)),
            // The length that `add_constraint` wrote: `m_end - m_begin` of the row's
            // own span (`pinyin.cpp:2582-2590`, `phonetic_lookup.cpp:61-86`).
            Selection::Continued | Selection::Completed => Ok(PinyinChoice::Span(
                usize::from(end).wrapping_sub(usize::from(begin)),
            )),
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
    /// Returns [`ChoosePredictedError`] from the store update of a bigram row.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a row of another kind (`pinyin.cpp:2593`), and a
    /// predecessor value shorter than its total (`memory_chunk.h:390`, from
    /// `pinyin.cpp:2630`).
    #[expect(clippy::panic_in_result_fn, reason = "the pin asserts here")]
    pub fn choose_predicted_candidate(
        &mut self,
        key: CandidateKey,
        kind: PinyinCandidateKind,
    ) -> Result<bool, ChoosePredictedError> {
        assert!(
            matches!(
                kind,
                PinyinCandidateKind::PredictedPrefix
                    | PinyinCandidateKind::PredictedBigram
                    | PinyinCandidateKind::PredictedPunctuation
            ),
            "the pin asserts at pinyin.cpp:2593"
        );
        let source = match kind {
            PinyinCandidateKind::PredictedPrefix => PredictedSource::Prefix,
            PinyinCandidateKind::PredictedBigram => PredictedSource::Bigram,
            // "The punctuation candidate does not have the frequency."
            PinyinCandidateKind::PredictedPunctuation => return Ok(true),
            // Not reached: the assert above.
            PinyinCandidateKind::NbestMatch
            | PinyinCandidateKind::Normal
            | PinyinCandidateKind::Addon
            | PinyinCandidateKind::Longer => std::process::abort(),
        };
        let Some(token) = key.token else {
            return Ok(false);
        };
        let trained = self.context.choose_predicted(self.instance, token, source);
        assert!(
            !matches!(trained, Err(UserStoreError::ShortUserBigramValue)),
            "the pin asserts at memory_chunk.h:390"
        );
        trained.map_err(|error| match error {
            UserStoreError::PartialUserBigramTail => ChoosePredictedError::PartialBigram,
            _ => ChoosePredictedError::Store,
        })
    }

    /// Runs `pinyin_remove_user_candidate` (`pinyin.cpp:3726-3768`) for a row with `key`
    /// and `kind`: removes the item of the row, its pronunciations and its frequency
    /// data from the context.
    ///
    /// # Errors
    ///
    /// Returns [`RemoveError`] for a row with no token and for a store refusal.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a row that is not a normal row of the user
    /// dictionary (`pinyin.cpp:3734`, `:3738`), a missing item, phrase-table row or
    /// indexed reading (`:3743`, `:3750`, `:3759`), and the user bigram mask over a key
    /// that is not a token (`ngram_bdb.cpp:199`), a gram shorter than its total
    /// (`memory_chunk.h:390`) or a gram that keeps a residual total (`ngram.cpp:70`).
    ///
    /// The kind is the caller's own argument.
    /// [`Context::has_complete_user_phrase`](crate::editor::Context::has_complete_user_phrase)
    /// answers the other row conditions for the row's token before the call: it is
    /// `true` only for a user token whose item, phrase-table row and indexed readings are
    /// all present. The bigram mask conditions concern stored data.
    #[expect(clippy::panic_in_result_fn, reason = "the pin asserts here")]
    pub fn remove_user_candidate(
        &mut self,
        key: CandidateKey,
        kind: PinyinCandidateKind,
    ) -> Result<(), RemoveError> {
        assert!(
            kind == PinyinCandidateKind::Normal,
            "the pin asserts at pinyin.cpp:3734"
        );
        let token = key.token.ok_or(RemoveError::NoToken)?;
        assert!(
            crate::dictionary::is_user_token(token),
            "the pin asserts at pinyin.cpp:3738"
        );
        let removed = self.context.remove_user_phrase(token);
        assert!(
            !matches!(removed, Ok(false) | Err(UserStoreError::UserReadingRemoval)),
            "the pin asserts at pinyin.cpp:3743, :3750, :3759"
        );
        assert!(
            !matches!(removed, Err(UserStoreError::NonTokenUserBigramKey)),
            "the pin asserts at ngram_bdb.cpp:199"
        );
        assert!(
            !matches!(removed, Err(UserStoreError::ShortUserBigramValue)),
            "the pin asserts at memory_chunk.h:390"
        );
        assert!(
            !matches!(removed, Err(UserStoreError::ResidualUserBigramGram)),
            "the pin asserts at ngram.cpp:70"
        );
        match removed {
            Ok(_) => Ok(()),
            Err(UserStoreError::PartialUserBigramTail) => Err(RemoveError::PartialBigram),
            Err(_) => Err(RemoveError::Store),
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
    /// # Panics
    ///
    /// Panics where the pin asserts: a cursor walk that requires a key in an empty
    /// column (`pinyin.cpp:3311`). The walk starts at column 0 and moves only to the
    /// `end` of a key, so [`Self::column_keys`] rules this out before the call where
    /// column 0 and each column below [`Self::column_count`] that a key ends at hold a
    /// key.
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
    /// # Panics
    ///
    /// Panics where the pin asserts: a cursor walk that requires a key in an empty
    /// column (`pinyin.cpp:3311`). The walk starts at column 0 and moves only to the
    /// `end` of a key, so [`Self::column_keys`] rules this out before the call where
    /// column 0 and each column below [`Self::column_count`] that a key ends at hold a
    /// key.
    ///
    /// # Aborts
    ///
    /// Aborts where the pin calls `abort()`: a cursor inside a key more than two bytes
    /// after the key's start (`pinyin.cpp:3488`). The cursor is first clamped to
    /// [`Self::parsed_input_length`]. The walk reads the first key of each column it
    /// reaches, so [`Self::column_keys`] rules this out before the call where no key has
    /// `begin < cursor < end` with `cursor - begin` above 2.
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
    /// # Panics
    ///
    /// Panics where the pin asserts: a cursor walk that requires a key in an empty
    /// column (`pinyin.cpp:3311`). The walk starts at column 0 and moves only to the
    /// `end` of a key, so [`Self::column_keys`] rules this out before the call where
    /// column 0 and each column below [`Self::column_count`] that a key ends at hold a
    /// key.
    pub fn zhuyin_aux_text(
        &self,
        cursor: InputPos,
        out: &mut impl core::fmt::Write,
    ) -> Result<bool, core::fmt::Error> {
        self.read().zhuyin_aux_text(cursor.get(), out)
    }

    /// Remembers `phrase` for each matching path through the current parse
    /// (`Context::remember_user_input`).
    ///
    /// `Ok` means that at least one path was added or merged.
    ///
    /// # Errors
    ///
    /// Returns [`RememberError`] where the pin returns `false`: a phrase that is empty or
    /// too long, a character with no token, and a walk that stored no path.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a character that resolves to more than four tokens
    /// (`phrase_large_table3.h:95`), an empty key matrix after all phrase characters
    /// resolve (`phonetic_key_matrix.h:103`), and, after a complete matching path, the
    /// asserts of `_add_phrase` (`phrase_large_table3.h:95`, `pinyin.cpp:554`, `:568`,
    /// `:571`).
    ///
    /// Each has a check before the call, which reads the state at the start of the call,
    /// for a phrase with no NUL. [`Self::phrase_tokens`] lists the tokens of each character
    /// and of `phrase`: `_add_phrase` asserts on more than four for the phrase, and on more
    /// than one in the user library. It also asserts where [`Self::token_phrase`] answers
    /// `None` for the one in the user library, an item that is gone while its phrase-table
    /// token remains, or reads it with another length or text than `phrase`. A check that
    /// meets words that do not convert cannot compare them, and counts them as different.
    /// [`Self::column_count`] is 0 for an empty matrix.
    ///
    /// The call runs `_add_phrase` once for each complete matching path, against the
    /// tables as the earlier paths left them. Where `phrase` has no token in the user
    /// library, the first path adds one (`pinyin.cpp:584-607`). With four tokens at the
    /// start of the call, a later matching path in the same call then panics on the fifth
    /// (`phrase_large_table3.h:95`). A check that counts four tokens with none in the user
    /// library as unsafe covers this case.
    ///
    /// The check does not cover a phrase with a NUL in its text. [`Self::phrase_tokens`]
    /// searches the full stored words, while the call reads the text as a C string and
    /// searches only the words before the NUL. A caller rejects such a phrase before it
    /// uses the check.
    pub fn remember_user_input(
        &mut self,
        phrase: &PhraseText,
        count: Option<u64>,
    ) -> Result<(), RememberError> {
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
    /// - [`ZhuyinInputMode::Zhuyin`]: the context's zhuyin scheme with the corrections
    ///   of the option word.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError::InputTooLong`] for keys longer than the segment graph can
    /// hold. The parse of the instance is then empty.
    pub fn parse(&mut self, mode: ZhuyinInputMode, keys: &[u8]) -> Result<usize, ParseError> {
        let text = crate::editor::parse::utf8_prefix(keys);
        match mode {
            ZhuyinInputMode::FullPinyin => self.bind().parse_full_more_zhuyin(text),
            ZhuyinInputMode::Zhuyin => self
                .bind()
                .parse_chewing_more(text, ChewingCorrections::FromOptions),
        }
    }

    /// The one-key full-pinyin probe (`zhuyin_parse_full_pinyin`) with the pinyin
    /// corrections masked. `None` is the pin's `false`.
    ///
    /// # Panics
    ///
    /// Panics for a key that holds an apostrophe: the pin's `parse_one_key` asserts
    /// (`pinyin_parser2.cpp:170`).
    #[must_use]
    pub fn parse_one_full_pinyin(&self, key: &[u8]) -> Option<PhoneticKey> {
        assert!(
            !key.contains(&b'\''),
            "the pin asserts at pinyin_parser2.cpp:170"
        );
        self.read()
            .parse_one_full_pinyin(scalar_key(key), PinyinCorrections::Masked)
    }

    /// The one-key chewing probe (`zhuyin_parse_chewing`) with the context's zhuyin
    /// scheme and the corrections of the option word. `None` is the pin's `false`.
    #[must_use]
    pub fn parse_one_zhuyin(&self, key: &[u8]) -> Option<PhoneticKey> {
        self.read()
            .parse_one_zhuyin(scalar_key(key), ChewingCorrections::FromOptions)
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
    /// Returns [`GuessError`] when a bigram row cannot be read as the pin reads it.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts in the lookup: a toned first initial-only key on a
    /// searched path (`pinyin_phrase3.h:152`), a gram shorter than its total
    /// (`memory_chunk.h:390`), and a Kyoto Cabinet read that fails after its size check
    /// (`ngram_kyotodb.cpp:138-139`).
    ///
    /// [`Self::column_keys`] rules out the first before the call: no column holds a toned
    /// initial-only key.
    pub fn guess_sentence(&mut self) -> Result<bool, GuessError> {
        let matrix_has_keys = self.matrix_has_keys();
        self.bind()
            .guess_sentence_with_matrix(matrix_has_keys)
            .map_err(GuessError::from_engine)
    }

    // zhuyin_guess_sentence_with_prefix, zhuyin.cpp:945-961.
    /// Runs the sentence lookup seeded with the tokens that `prefix` resolves to, and
    /// stores those tokens as the prediction prefixes. `None` resolves to no token.
    ///
    /// # Errors
    ///
    /// Returns [`GuessError`] when a bigram row cannot be read as the pin reads it.
    ///
    /// # Panics
    ///
    /// Panics where [`Self::guess_sentence`] does, and where the pin's `_compute_prefixes`
    /// asserts: more than four tokens for one prefix suffix (`phrase_large_table3.h:95`).
    /// [`Self::phrase_tokens`] lists the tokens of each suffix of the prefix, for a prefix
    /// with no NUL.
    ///
    /// The check does not cover a prefix with a NUL in its text. [`Self::phrase_tokens`]
    /// searches the full stored words, while the call reads the prefix as a C string and
    /// looks up only the words before the NUL. A caller rejects such a prefix before it
    /// uses the check.
    pub fn guess_sentence_with_prefix(
        &mut self,
        prefix: Option<&PhraseText>,
    ) -> Result<bool, GuessError> {
        let matrix_has_keys = self.matrix_has_keys();
        self.bind()
            .guess_sentence_with_prefix(prefix, matrix_has_keys)
            .map_err(GuessError::from_engine)
    }

    /// Whether the libzhuyin parse matrix holds a key.
    #[must_use]
    pub(crate) fn matrix_has_keys(&self) -> bool {
        self.read().zhuyin_matrix_has_keys()
    }

    /// Runs the libzhuyin candidate guess at the caller's `offset`: removes the
    /// candidates, then adds the rows of the lookup: the spans that end at the offset
    /// before the cursor, the spans that start at it after the cursor. Each row carries
    /// its own span.
    ///
    /// Returns false, with no row, when the parse matrix holds no key or the instance
    /// holds no composition. A lookup into a matrix with a key returns true, also when
    /// no candidate spans the offset.
    ///
    /// # Errors
    ///
    /// Returns [`CandidatesError`]. The list is then empty.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an offset past the reserved slot of the matrix
    /// (`phonetic_key_matrix.h:103`), an offset that follows a lone zero key
    /// (`zhuyin.cpp:1453`), a toned first initial-only key on a searched path
    /// (`pinyin_phrase3.h:152`), a gram shorter than its total (`memory_chunk.h:390`), a
    /// zero unigram total at a searched row (`zhuyin.cpp:1261`), and a Kyoto Cabinet
    /// read that fails after its size check (`ngram_kyotodb.cpp:138-139`).
    ///
    /// Four of these have checks before the call: an `offset` below
    /// [`Self::column_count`] rules out the first, [`Self::column_keys`] the second and
    /// the third (no toned initial-only key in any column), and a nonzero
    /// [`Context::unigram_total`](crate::editor::Context::unigram_total) the fifth.
    pub fn guess_candidates(
        &mut self,
        offset: Column,
        before_cursor: bool,
    ) -> Result<bool, CandidatesError> {
        // Both candidate exports free their rows before any check, leaving sentence
        // results intact (074a2219, zhuyin.cpp:1468-1471,1548-1551), so every refusal
        // below leaves an empty list.
        self.clear_candidates();
        if !self.matrix_has_keys() || !self.is_composing() {
            return Ok(false);
        }
        self.lookup_candidates(offset, before_cursor)?;
        // The pin answers `true` for a valid lookup into a non-empty matrix even when no
        // candidate spans the offset (074a2219, zhuyin.cpp:1460-1551). The empty matrix
        // was refused above.
        Ok(true)
    }

    /// Runs the libzhuyin candidate lookup at the caller's `offset` and adds its rows to
    /// the candidates: the spans that end at the offset before the cursor, the spans
    /// that start at it after the cursor.
    ///
    /// # Errors
    ///
    /// Returns [`CandidatesError`]. No row is added.
    ///
    /// # Panics
    ///
    /// Panics where [`Self::guess_candidates`] does.
    pub(crate) fn lookup_candidates(
        &mut self,
        offset: Column,
        before_cursor: bool,
    ) -> Result<(), CandidatesError> {
        let normalized = self
            .read()
            .candidate_lookup_column(offset.get(), crate::editor::engine::Law::Zhuyin);
        let (mut view, candidates) = self
            .instance
            .bind_candidates(&self.context.runtime, self.context.live());
        view.publish_zhuyin_candidates(normalized, before_cursor, candidates)
            .map_err(CandidatesError::from_engine)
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
    /// Returns [`ChooseError`] when the constraint walk cannot read a bigram row as the
    /// pin reads it.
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
            ZhuyinCandidateKind::BestMatch => {
                return Ok(ZhuyinChoice::Sentence {
                    columns: self.read().pin_matrix_columns(),
                });
            }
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
        outcome.map_err(ChooseError::from_engine)?;
        Ok(ZhuyinChoice::Cursor(answer))
    }
}

/// One key spelling, or the empty key when the bytes are not UTF-8.
fn scalar_key(key: &[u8]) -> &str {
    core::str::from_utf8(key).unwrap_or_default()
}
