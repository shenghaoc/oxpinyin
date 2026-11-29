//! `pinyin_remember_user_input`: stores a phrase with each pronunciation path the
//! current parse gives it.

use core::cell::RefCell;

use crate::dictionary::model::Dictionary as _;
use crate::dictionary::user::{PinyinKey, toned_key};
use crate::dictionary::vocab::{MAX_PHRASE_LENGTH, PhraseText, SyllableKey, USER_DICTIONARY};
use crate::editor::context::Context;
use crate::editor::engine::{EngineError, MatrixKey, key_pronounced_by, remember_walk};
use crate::editor::flavor::Pinyin;
use crate::editor::import::ImportPlan;
use crate::editor::instance::Instance;

impl Context<Pinyin> {
    // pinyin.cpp:3578-3666, phonetic_key_matrix.h:102, pinyin.cpp:554.
    /// Remembers `phrase` for each matching path through the current parse of
    /// `instance`. An absent `count` selects the default phrase count. Returns true if
    /// at least one path was added or merged. An invalid phrase length, a character
    /// without a token, no matching path or a store refusal returns false. A later
    /// failure can return false after earlier paths were already stored.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] when a lookup of the walk fails. Earlier paths stay
    /// stored.
    ///
    /// # Aborts
    ///
    /// An empty key matrix aborts after all phrase characters resolve. A character
    /// resolving to more than four tokens aborts. After a complete matching path, a
    /// whole phrase resolving to more than four tokens aborts.
    pub(crate) fn remember_user_input(
        &mut self,
        instance: &Instance<Pinyin>,
        phrase: &PhraseText,
        count: Option<u64>,
    ) -> Result<bool, EngineError> {
        // 074a2219 pinyin.cpp:3677-3681 checks the character count before
        // _pre_compute_tokens. A failed g_utf8_to_ucs4 leaves that count zero.
        // Stop counting at the refusal boundary: oversized known-character
        // strings must not reach the per-character dictionary lookups.
        let phrase_length = phrase.phrase_length();
        if phrase_length == 0 || phrase_length >= MAX_PHRASE_LENGTH {
            return Ok(false);
        }
        // 074a2219 pinyin.cpp:3098-3130, 3685-3695: _pre_compute_tokens runs
        // next, before anything reads the matrix. Each character's search, in
        // order, goes through `get_first_token`, whose validating
        // `reduce_tokens` asserts on more than four tokens
        // (`phrase_large_table3.h:95`); a search with no token refuses. Search
        // the loaded system and user tables, as lookup_tokens does.
        let mut tokens = Vec::with_capacity(phrase_length);
        let columns = {
            let read = instance.read(&self.runtime, self.live());
            for word in phrase.outward_words() {
                let found = read.dict.tokens_for_ucs4(&[word]);
                match found.first() {
                    None => return Ok(false),
                    Some(_) if found.len() > 4 => std::process::abort(),
                    Some(&token) => tokens.push(token),
                }
            }
            let Some(columns) = read.matrix_columns() else {
                std::process::abort();
            };
            columns
        };
        // Each callback borrows the context for its own dictionary read or store write.
        let this = RefCell::new(self);
        let mut pronounces = |key: MatrixKey, index: usize| -> Result<bool, EngineError> {
            let Some(&token) = tokens.get(index) else {
                return Ok(false);
            };
            key_pronounced_by(&this.borrow().runtime.dict(), key, token)
        };
        let mut add = |path: &[MatrixKey]| -> Result<bool, EngineError> {
            Ok(this.borrow_mut().add_remembered_path(phrase, path, count))
        };
        remember_walk(&columns, phrase_length, &mut pronounces, &mut add)
    }

    /// One complete path of `_remember_phrase_recur` reaching `_add_phrase`
    /// (`pinyin.cpp:3600-3610`, `:508-600`): the path-length bounds, then the
    /// preflight that aborts where `_add_phrase` asserts (`:554`, `:568`,
    /// `:571`, `reduce_tokens`), then the store write. The
    /// import path's preflight serves both.
    fn add_remembered_path(
        &mut self,
        phrase: &PhraseText,
        path: &[MatrixKey],
        count: Option<u64>,
    ) -> bool {
        if path.is_empty() || path.len() > MAX_PHRASE_LENGTH {
            return false;
        }
        let Some(keys) = path
            .iter()
            .map(|key| {
                // The matrix key as it is, with or without a syllable-table
                // row: `_remember_phrase_recur` pushes the matrix's own key and
                // `_add_phrase` stores it (`pinyin.cpp:3594-3606`, `:3647-3663`;
                // `phonetic_key_matrix.cpp:285-306` at 074a2219).
                toned_key(SyllableKey::from_matrix_key(key.key()).index(), key.tone())
            })
            .collect::<Option<Vec<PinyinKey>>>()
        else {
            return false;
        };
        let (phrase, keys) = match self.plan_add(USER_DICTIONARY, phrase.clone(), keys) {
            ImportPlan::Abort => std::process::abort(),
            ImportPlan::Refuse | ImportPlan::LookupFailed => return false,
            // The plan hands the phrase and keys back unchanged.
            ImportPlan::Add { phrase, keys, .. } => (phrase, keys),
        };
        // `if (-1 == count) count = default_count;` otherwise the `gint` is
        // used as the `guint32` it becomes (`pinyin.cpp:520-524`, the same
        // `_add_phrase` the import path calls): -2 is 4294967294, so a count
        // below -1 is accepted and exported as it went in.
        self.runtime
            .user_store_mut()
            .add_phrase(&phrase, &keys, count)
            .is_ok()
    }
}
