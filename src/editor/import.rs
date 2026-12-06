//! Shared import-iterator planning and adds for both C-ABI facades: the
//! iterator's length gate, the phrase-table search, the pin's assertions
//! before a phrase is added, and the add calls.

use crate::dictionary::user::{PinyinKey, UserStore};
use crate::dictionary::vocab::{MAX_PHRASE_LENGTH, PhraseText};
use crate::editor::runtime::RuntimeDict;

use crate::editor::context::Context;
use crate::editor::flavor::Flavor;

/// Why an import did not reach its add.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum ImportError {
    // The Rust boundary emits one warning and returns false for this failure. There is no
    // corresponding pin lookup failure.
    /// The phrase-table probe failed before an add could be planned.
    #[error("the phrase-table probe failed")]
    LookupFailed,
}

/// What an import add does with one phrase/reading pair before it writes.
pub(crate) enum ImportPlan {
    /// The supplied phrase or reading was refused before adding it.
    Refuse,
    /// [`ImportError::LookupFailed`].
    LookupFailed,
    /// The add goes ahead, with the same-library token the phrase table
    /// already holds for the phrase, if any.
    Add {
        /// The imported phrase text.
        phrase: PhraseText,
        /// Its parsed keys, in the active facade's reading.
        keys: Vec<PinyinKey>,
        /// The same-library token the phrase table already holds.
        original: Option<u32>,
    },
}

impl<F: Flavor> Context<F> {
    /// Imports `phrase` with the full-pinyin reading `pinyin` into library `index`, as
    /// `pinyin_iterator_add_phrase` does (`pinyin.cpp:614-652`, `_add_phrase` at
    /// `:514-611`). `Self::plan_import_pinyin` parses the reading and checks the pair;
    /// `Self::commit_import` then adds it. An absent count uses the default phrase count.
    ///
    /// # Errors
    ///
    /// [`ImportError`] where the phrase-table probe fails. Nothing is written.
    ///
    /// # Panics
    ///
    /// Panics where the pin's `_add_phrase` asserts: more than four tokens for the phrase
    /// (`phrase_large_table3.h:95`), two tokens in the target library (`pinyin.cpp:554`),
    /// and a token whose item has another length or other words (`:568`, `:571`).
    ///
    /// Each has a check before the call, for a phrase with no NUL. On a session of this
    /// context, [`Session::phrase_tokens`](crate::editor::Session::phrase_tokens) lists
    /// the phrase's tokens: the call panics on more than four, and on more than one in
    /// library `index`. It also panics where
    /// [`Session::token_phrase`](crate::editor::Session::token_phrase) answers `None`
    /// for the one in library `index`, an item that is gone while its phrase-table token
    /// remains, or reads it with another length or text than `phrase`. A check that meets
    /// words that do not convert cannot compare them, and counts them as different.
    ///
    /// The check does not cover a phrase with a NUL in its text.
    /// [`Session::phrase_tokens`](crate::editor::Session::phrase_tokens) searches the
    /// full stored words, while the import reads the text as a C string and searches only
    /// the words before the NUL. A caller rejects such a phrase before it uses the check.
    pub fn import_pinyin(
        &mut self,
        index: u8,
        phrase: PhraseText,
        pinyin: &[u8],
        count: Option<u64>,
    ) -> Result<bool, ImportError> {
        let plan = self.plan_import_pinyin(index, phrase, pinyin);
        self.import(index, plan, count)
    }

    /// Imports `phrase` with the direct zhuyin reading `reading` into library `index`, as
    /// `zhuyin_iterator_add_phrase` does (`zhuyin.cpp:500-534`, `_add_phrase` at
    /// `:400-458`). An absent count uses the default phrase count.
    ///
    /// # Errors
    ///
    /// [`ImportError`] where the phrase-table probe fails. Nothing is written.
    ///
    /// # Panics
    ///
    /// Panics where the pin's `_add_phrase` asserts: more than four tokens for the phrase
    /// (`phrase_large_table3.h:95`), two tokens in the target library (`zhuyin.cpp:440`),
    /// and a token whose item has another length or other words (`:454`, `:457`).
    ///
    /// Each has a check before the call, for a phrase with no NUL. On a session of this
    /// context, [`Session::phrase_tokens`](crate::editor::Session::phrase_tokens) lists
    /// the phrase's tokens: the call panics on more than four, and on more than one in
    /// library `index`. It also panics where
    /// [`Session::token_phrase`](crate::editor::Session::token_phrase) answers `None`
    /// for the one in library `index`, an item that is gone while its phrase-table token
    /// remains, or reads it with another length or text than `phrase`. A check that meets
    /// words that do not convert cannot compare them, and counts them as different.
    ///
    /// The check does not cover a phrase with a NUL in its text.
    /// [`Session::phrase_tokens`](crate::editor::Session::phrase_tokens) searches the
    /// full stored words, while the import reads the text as a C string and searches only
    /// the words before the NUL. A caller rejects such a phrase before it uses the check.
    pub fn import_zhuyin(
        &mut self,
        index: u8,
        phrase: PhraseText,
        reading: &[u8],
        count: Option<u64>,
    ) -> Result<bool, ImportError> {
        let plan = self.plan_import_zhuyin(index, phrase, reading);
        self.import(index, plan, count)
    }

    /// Applies one import plan: a refusal is `false`, an add is the add call's answer.
    fn import(
        &mut self,
        index: u8,
        plan: ImportPlan,
        count: Option<u64>,
    ) -> Result<bool, ImportError> {
        match plan {
            ImportPlan::Refuse => Ok(false),
            ImportPlan::LookupFailed => Err(ImportError::LookupFailed),
            ImportPlan::Add {
                phrase,
                keys,
                original,
            } => Ok(self.commit_import(index, &phrase, &keys, original, count)),
        }
    }

    // The iterator checks length before _add_phrase, pinyin.cpp:639–646 and
    // zhuyin.cpp:525–532.
    /// Plans an import for a phrase and its parsed reading. The declared phrase length must
    /// be between one and fifteen UCS-4 words and equal the number of keys. Admitted pairs
    /// proceed to [`Self::plan_add`].
    #[must_use]
    pub(crate) fn plan_import(
        &self,
        index: u8,
        phrase: PhraseText,
        keys: Vec<PinyinKey>,
    ) -> ImportPlan {
        asserted(self.probe_import(index, phrase, keys))
    }

    /// [`Self::plan_import`]'s plan, or the pin site of the assert that the import
    /// reaches. The import and the fuzz probe read this one condition.
    fn probe_import(
        &self,
        index: u8,
        phrase: PhraseText,
        keys: Vec<PinyinKey>,
    ) -> Result<ImportPlan, &'static str> {
        let length = phrase.phrase_length();
        if length == 0 || length >= MAX_PHRASE_LENGTH || length != keys.len() {
            return Ok(ImportPlan::Refuse);
        }
        probe_add(
            index,
            &self.runtime.dict(),
            self.runtime.user_store(),
            phrase,
            keys,
        )
    }

    /// [`Self::plan_import_pinyin`]'s plan, or the pin site of the assert that it reaches.
    fn probe_import_pinyin(
        &self,
        index: u8,
        phrase: PhraseText,
        pinyin: &[u8],
    ) -> Result<ImportPlan, &'static str> {
        let Some(keys) = pinyin_import_keys(crate::editor::parse::utf8_prefix(pinyin)) else {
            return Ok(ImportPlan::Refuse);
        };
        self.probe_import(index, phrase, keys)
    }

    /// Plans an import of `phrase` with the full-pinyin reading `pinyin`. A reading that
    /// does not parse refuses. A parsed reading proceeds to `Self::plan_import`.
    ///
    /// The parser reads bytes, as the pin's does (`pinyin.cpp:638`): the keys before an
    /// invalid UTF-8 sequence stand, and what follows it is never parsed.
    ///
    /// The parse is `FullPinyinParser2::parse` under `PINYIN_CORRECT_ALL | USE_TONE`
    /// (`pinyin.cpp:629-637`, `pinyin_parser2.cpp:217-381`): the longest
    /// parsable prefix, fewest keys, as toned store keys. A key that does not fit the
    /// store's key layout refuses.
    ///
    /// The whole reading is parsed. The pin's `parse_value_t` keeps its steps
    /// in `gint16`s (`pinyin_parser2.cpp:67-70`), so its parse stops at byte
    /// 32767; that width is a language artefact
    /// (`docs/findings/upstream-divergences.md#the-full-pinyin-parses-16-bit-steps`).
    ///
    /// # Panics
    ///
    /// Panics where the pin's `_add_phrase` asserts: more than four tokens for the phrase
    /// (`phrase_large_table3.h:95`), two tokens in the target library (`pinyin.cpp:554`),
    /// and a token whose item has another length or other words (`:568`, `:571`).
    #[must_use]
    pub(crate) fn plan_import_pinyin(
        &self,
        index: u8,
        phrase: PhraseText,
        pinyin: &[u8],
    ) -> ImportPlan {
        asserted(self.probe_import_pinyin(index, phrase, pinyin))
    }

    /// Whether [`Self::plan_import_pinyin`] of this pair panics at one of the pin's
    /// asserts. Reads only. For the in-tree fuzz harness, which skips such a call.
    #[cfg(fuzzing)]
    #[must_use]
    pub(crate) fn import_pinyin_asserts(
        &self,
        index: u8,
        phrase: PhraseText,
        pinyin: &[u8],
    ) -> bool {
        self.probe_import_pinyin(index, phrase, pinyin).is_err()
    }

    /// Plans an import of `phrase` with the direct zhuyin reading `reading`. A reading
    /// that does not parse refuses. A parsed reading proceeds to `Self::plan_import`.
    ///
    /// A reading that is UTF-8 is parsed in full. Before an invalid sequence, the reading
    /// ends after its last ASCII space or apostrophe, or is empty when it has none: the
    /// invalid sequence spoils the key that holds it.
    ///
    /// # Panics
    ///
    /// Panics where the pin's `_add_phrase` asserts: more than four tokens for the phrase
    /// (`phrase_large_table3.h:95`), two tokens in the target library (`zhuyin.cpp:440`),
    /// and a token whose item has another length or other words (`:454`, `:457`).
    #[must_use]
    pub(crate) fn plan_import_zhuyin(
        &self,
        index: u8,
        phrase: PhraseText,
        reading: &[u8],
    ) -> ImportPlan {
        let valid = crate::editor::parse::utf8_prefix(reading);
        let reading = if valid.len() == reading.len() {
            valid
        } else {
            valid.rfind([' ', '\'']).map_or("", |end| &valid[..=end])
        };
        let options = crate::input::OptionBits::USE_TONE | crate::input::OptionBits::FORCE_TONE;
        let Some(keys) = crate::input::parser::parse_zhuyin_direct(reading, options)
            .into_iter()
            .map(|(key, tone)| crate::dictionary::user::toned_key(key.index(), tone))
            .collect::<Option<Vec<PinyinKey>>>()
        else {
            return ImportPlan::Refuse;
        };
        self.plan_import(index, phrase, keys)
    }

    // _add_phrase probes the existing tokens first, pinyin.cpp:569–604.
    /// Probes the current phrase tables for an add without writing. [`Self::commit_import`]
    /// applies the resulting add plan.
    #[must_use]
    pub(crate) fn plan_add(
        &self,
        index: u8,
        phrase: PhraseText,
        keys: Vec<PinyinKey>,
    ) -> ImportPlan {
        plan_add(
            index,
            &self.runtime.dict(),
            self.runtime.user_store(),
            phrase,
            keys,
        )
    }

    /// The add calls of `_add_phrase` for a planned [`ImportPlan::Add`]:
    /// `false` for a system library that is not visible, otherwise the add
    /// into that system library (with the phrase table's same-library
    /// token, if any) or into the `USER_FILE` library. Each add commits at once.
    /// An absent count uses the default phrase count. Counts above `u32::MAX`
    /// use `u32::MAX`.
    pub(crate) fn commit_import(
        &mut self,
        index: u8,
        phrase: &PhraseText,
        keys: &[PinyinKey],
        original: Option<u32>,
        count: Option<u64>,
    ) -> bool {
        let dict = self.runtime.dict();
        let is_system = dict.is_system_library(index);
        if is_system && !dict.library_visible(index) {
            return false;
        }
        let user = self.runtime.user_store_mut();
        if is_system {
            // The selected token comes from the combined phrase-table search,
            // including prior imported system-library items.
            user.add_system_phrase_in(index, original, phrase, keys, count)
                .is_ok()
        } else {
            user.add_phrase_in(index, phrase, keys, count).is_ok()
        }
    }
}

/// The full-pinyin reading of an import as toned store keys, `None` for a reading that
/// does not parse or a key that does not fit the store's key layout.
fn pinyin_import_keys(pinyin: &str) -> Option<Vec<PinyinKey>> {
    let options = crate::input::OptionBits::PINYIN_CORRECT_ALL | crate::input::OptionBits::USE_TONE;
    crate::input::graph::SegmentGraph::build_with_options(pinyin.as_bytes(), options).and_then(
        |graph| {
            graph
                .fewest_keys(options)
                .iter()
                .map(|edge| crate::dictionary::user::toned_key(edge.key().index(), edge.tone()))
                .collect::<Option<Vec<PinyinKey>>>()
        },
    )
}

/// Plans one add against the loaded phrase tables: the shared half of
/// `_add_phrase`, after the facade has parsed the reading and checked its
/// length.
///
/// # Panics
///
/// Panics where the pin asserts: more than four tokens for the phrase
/// (`phrase_large_table3.h:95`), two tokens in the target library (`pinyin.cpp:554`,
/// `zhuyin.cpp:440`), and a token whose item has another length or other words
/// (`pinyin.cpp:568`, `:571`; `zhuyin.cpp:454`, `:457`).
#[must_use]
fn plan_add(
    index: u8,
    dict: &RuntimeDict<'_>,
    user: &UserStore,
    phrase: PhraseText,
    keys: Vec<PinyinKey>,
) -> ImportPlan {
    asserted(probe_add(index, dict, user, phrase, keys))
}

/// The plan of a probe. Panics at the pin site that the probe names.
fn asserted(plan: Result<ImportPlan, &'static str>) -> ImportPlan {
    if let Err(site) = plan {
        assert!(site.is_empty(), "the pin asserts at {site}");
    }
    // Not reached for an `Err`: the assert above.
    plan.unwrap_or_else(|_| std::process::abort())
}

/// [`plan_add`]'s plan, or the pin site of the assert that the add reaches.
fn probe_add(
    index: u8,
    dict: &RuntimeDict<'_>,
    user: &UserStore,
    phrase: PhraseText,
    keys: Vec<PinyinKey>,
) -> Result<ImportPlan, &'static str> {
    let length = phrase.phrase_length();
    let Ok(tokens) = phrase_table_tokens(user, dict, &phrase) else {
        return Ok(ImportPlan::LookupFailed);
    };
    if tokens.len() > 4 {
        return Err("phrase_large_table3.h:95");
    }
    // The pin walks the phrase table's tokens for the phrase. Two tokens in
    // the same sub-index library trip
    // `assert(PHRASE_INDEX_LIBRARY_INDEX(token) != index)`; a lone one whose
    // phrase-index item has another length trips
    // `assert(phrase_length == item.get_phrase_length())`, and one of the
    // same length with other text the `memcmp` assert. The phrase table is
    // the `user_phrase_index` membership plus the system phrase index; the
    // item text is read without its pronunciation view.
    let same_library: Vec<u32> = tokens
        .into_iter()
        .filter(|token| crate::dictionary::vocab::phrase_index_library_index(*token) == index)
        .collect();
    if same_library.len() > 1 {
        return Err("pinyin.cpp:554, zhuyin.cpp:440");
    }
    if let Some(&token) = same_library.first() {
        let item_text = dict.token_text(token);
        // A missing item leaves the pin's PhraseItem at length zero, which
        // asserts before any import mutation. The stored length first, then
        // every stored word.
        let same_length = item_text
            .as_ref()
            .is_some_and(|text| text.phrase_length() == length);
        let same_words = item_text.as_ref().is_some_and(|text| {
            text.stored_words().map_or_else(
                || text.outward_words().eq(phrase.outward_words()),
                |words| words.iter().copied().eq(phrase.outward_words()),
            )
        });
        if !(same_length && same_words) {
            return Err("pinyin.cpp:568, :571, zhuyin.cpp:454, :457");
        }
    }
    // The pin walks the tokens and asserts for any library index; only then
    // does `get_range` reject a library that is not loaded. The loaded
    // libraries are the configured rows', whatever their index
    // (`pinyin.cpp:303-321,377-392,588-608` at 074a2219).
    if !user.has_user_library(index) && !user.is_system_library(index) {
        return Ok(ImportPlan::Refuse);
    }
    Ok(ImportPlan::Add {
        phrase,
        keys,
        original: same_library.first().copied(),
    })
}

/// Search the system table followed by the user table, then concatenate the
/// per-library arrays as `reduce_tokens` does. Duplicates remain
/// observable.
fn phrase_table_tokens(
    user: &UserStore,
    dict: &RuntimeDict<'_>,
    phrase: &PhraseText,
) -> Result<Vec<u32>, ()> {
    let words: Vec<u32> = phrase.outward_words().collect();
    let mut tokens = dict.system().tokens_for_ucs4(&words).map_err(|_| ())?;
    tokens.extend(user.phrase_table_tokens_for_ucs4(&words).map_err(|_| ())?);
    tokens.retain(|token| dict.phrase_table_token_enabled(*token));
    crate::dictionary::model::sort_tokens_by_library(&mut tokens);
    Ok(tokens)
}

#[cfg(test)]
mod tests;
