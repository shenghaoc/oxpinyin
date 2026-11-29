//! Sentence guessing, text retrieval, and candidate generation.
//!
//! [`zhuyin_guess_sentence`] and [`zhuyin_guess_sentence_with_prefix`]
//! decode the parsed input. [`zhuyin_get_sentence`] retrieves sentence text,
//! and [`zhuyin_get_character_offset`] maps a cursor to a character offset.
//! [`zhuyin_guess_candidates_before_cursor`] and
//! [`zhuyin_guess_candidates_after_cursor`] build candidate lists.
//! Inspect and select their rows through [`crate::candidates`].

use std::os::raw::c_char;

use oxpinyin::editor::CharacterOffset;

use crate::ffi::{borrow_or_return, write_if_nonnull};
use crate::state::{instance_mut, instance_ref};
use crate::types::ZhuyinInstance;

/// Guess a sentence from saved pinyin keys.
///
/// # C signature
/// ```c
/// bool zhuyin_guess_sentence(zhuyin_instance_t * instance);
/// ```
///
/// Decode the current key matrix. Returns whether the lookup found a sentence. A keyless guess
/// returns false and can leave earlier sentence rows available.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle. The serial-calls rule
/// applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_guess_sentence(instance: *mut ZhuyinInstance) -> bool {
    let mut inst = borrow_or_return!(instance, instance_mut, false);
    let matrix_has_keys = inst.core.zhuyin_matrix_has_keys();
    let result = inst.core.guess_sentence_with_matrix(matrix_has_keys);
    oxpinyin::abi::guess_result(result, "zhuyin_guess_sentence", crate::ffi::log_warning)
}

/// Logs one warning for a lookup that would read past a predecessor's system
/// or user bigram value. Returns `true` when it logs the warning.
pub(crate) fn refuse_lookup_gram(name: &str, error: &oxpinyin::conversion::EngineError) -> bool {
    oxpinyin::abi::refuse_lookup_gram(name, error, crate::ffi::log_warning)
}

/// Guess a sentence seeded with prefix tokens.
///
/// # C signature
/// ```c
/// bool zhuyin_guess_sentence_with_prefix(zhuyin_instance_t * instance,
///                                        const char * prefix);
/// ```
///
/// Decode the current key matrix using the matching suffixes of the supplied prefix as seeds.
/// Returns whether the lookup found a sentence. A keyless guess returns false and can leave
/// earlier sentence rows available.
///
/// # Aborts
///
/// A suffix of the prefix that resolves to more than four tokens aborts (`phrase_large_table3.h:95`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `prefix` is a
/// string. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_guess_sentence_with_prefix(
    instance: *mut ZhuyinInstance,
    prefix: *const c_char,
) -> bool {
    let mut inst = borrow_or_return!(instance, instance_mut, false);
    // `m_prefixes` becomes `[sentence_start]` and the prefix adds what it
    // converts to (`zhuyin.cpp:949-953`); `None` adds nothing.
    let prefix = oxpinyin::abi::prefix_text(
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(prefix) },
    );
    // `_compute_prefixes` runs first, whatever the matrix holds, and reduces
    // each tail substring's search with the validating `reduce_tokens`
    // (`zhuyin.cpp:933`, `:953`), which asserts on more than four tokens
    // (`phrase_large_table3.h:95`).
    let matrix_has_keys = inst.core.zhuyin_matrix_has_keys();
    let result = inst
        .core
        .guess_sentence_with_prefix(prefix.as_ref(), matrix_has_keys);
    oxpinyin::abi::guess_result(
        result,
        "zhuyin_guess_sentence_with_prefix",
        crate::ffi::log_warning,
    )
}

/// Get the decoded text of the top-ranked sentence.
///
/// # C signature
/// ```c
/// bool zhuyin_get_sentence(zhuyin_instance_t * instance,
///                          char ** sentence);
/// ```
///
/// A null `instance` or a missing top-ranked row returns `false` without
/// writing. The pin checks for empty results and reads row zero
/// (`zhuyin.cpp:988-992`).
///
/// If the row exists, the function returns `true`. A null `sentence`
/// skips the write. Otherwise, the function writes the decoded string to
/// `*sentence`, or null if no phrase converts. The caller frees a non-null
/// string with `g_free` (`zhuyin.cpp:982-999`, `lookup/lookup.cpp:27-70`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `sentence` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_sentence(
    instance: *mut ZhuyinInstance,
    sentence: *mut *mut c_char,
) -> bool {
    let inst = borrow_or_return!(instance, instance_ref, false);
    // The pin answers from `m_nbest_results` alone: with no row — no
    // `zhuyin_guess_sentence` since the last reset — it returns `false` and
    // leaves `*sentence` untouched (`zhuyin.cpp:988-989`). The raw preedit
    // is never an answer.
    if !inst.core.sentence_lookup_active() {
        return false;
    }
    match inst.core.sentence_phrases(0) {
        Some(phrases) => {
            // The allocator's result, NULL where the pin's would be; the
            // answer is `true` (`lookup.cpp:69`).
            // SAFETY: The entry point guarantees Out-parameters: a non-NULL sentence destination is aligned
            // and writable without conflicting with live borrows, including the phrase inputs. Its
            // contents need not be initialized.
            write_if_nonnull!(sentence, crate::ffi::sentence_text(phrases));
            true
        }
        None => false,
    }
}

// zhuyin.cpp:2148-2196, zhuyin.cpp:2110.
/// Get the character offset within `phrase` for a lookup byte offset.
///
/// # C signature
/// ```c
/// bool zhuyin_get_character_offset(zhuyin_instance_t * instance,
///                                  const char * phrase,
///                                  size_t offset, size_t * length);
/// ```
///
/// Each key must match a reading of the next phrase character. A separator or terminal zero
/// key matches a zero-initial reading. When a matching key ends past `offset`, return true
/// and write the number of characters consumed before that key. Otherwise, consume the
/// character and continue along the path.
///
/// Early failure, including an empty matrix or a phrase character without a token, leaves
/// `length` untouched. A walk that finds no matching path writes zero and returns false.
///
/// # Aborts
///
/// An offset outside a nonempty matrix, a failed offset or recursion assertion, or a character
/// resolving to more than four tokens aborts.
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle, `phrase` is a string
/// and `length` is an out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_get_character_offset(
    instance: *mut ZhuyinInstance,
    phrase: *const c_char,
    offset: usize,
    length: *mut usize,
) -> bool {
    let inst = borrow_or_return!(instance, instance_ref, false);
    // `assert(offset < matrix.size())` follows the empty-matrix `false`,
    // before the phrase is converted.
    let columns = inst.core.pin_matrix_columns();
    if columns > 0 && offset >= columns {
        std::process::abort();
    }
    let text = oxpinyin::abi::utf8_to_ucs4(
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(phrase) },
    )
    .unwrap_or_default();
    let char_count = match inst
        .core
        .character_offset(&text, offset, oxpinyin::abi::Law::Zhuyin)
    {
        Ok(CharacterOffset::Found(char_count)) => char_count,
        // The walk's own `false` still stores the length it reached
        // (`*plength = length`, `zhuyin.cpp:2192`); the earlier returns (no
        // keys, empty phrase, a character without a token) leave it
        // untouched.
        Ok(CharacterOffset::NoPath) => {
            write_if_nonnull!(length, 0);
            return false;
        }
        Ok(CharacterOffset::Refused) => return false,
        // Register row 19: the recursion's `assert(size > 0)`
        // (`zhuyin.cpp:2110`), the entry's `assert(offset <
        // matrix.size())` (`:2158`) and `_check_offset` (`:1453` via
        // `:2159`); and `_pre_compute_tokens`' `reduce_tokens` count
        // assert (`:2080`, `phrase_large_table3.h:95`).
        Err(_) => std::process::abort(),
    };
    write_if_nonnull!(length, char_count);
    true
}

/// Guess candidates at the after-cursor offset.
///
/// # C signature
/// ```c
/// bool zhuyin_guess_candidates_after_cursor(zhuyin_instance_t * instance,
///                                            size_t offset);
/// ```
///
/// Replace the instance's candidate list, including on a keyless refusal. Returns false when
/// lookup cannot proceed. True can mean an empty list. Inside a chewing key the lookup can
/// publish only sentence rows.
///
/// # Aborts
///
/// An offset that fails the matrix offset assertion aborts (`zhuyin.cpp:1453`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle. The serial-calls rule
/// applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_guess_candidates_after_cursor(
    instance: *mut ZhuyinInstance,
    offset: usize,
) -> bool {
    let mut inst = borrow_or_return!(instance, instance_mut, false);
    guess_candidates(&mut inst, offset, false)
}

/// Guess candidates at the before-cursor offset.
///
/// # C signature
/// ```c
/// bool zhuyin_guess_candidates_before_cursor(zhuyin_instance_t * instance,
///                                             size_t offset);
/// ```
///
/// Replace the instance's candidate list, including on a keyless refusal. Returns false when
/// lookup cannot proceed. True can mean an empty list. Only spans ending at the normalized
/// cursor qualify.
///
/// # Aborts
///
/// An offset that fails the matrix offset assertion aborts (`zhuyin.cpp:1453`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle. The serial-calls rule
/// applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn zhuyin_guess_candidates_before_cursor(
    instance: *mut ZhuyinInstance,
    offset: usize,
) -> bool {
    let mut inst = borrow_or_return!(instance, instance_mut, false);
    guess_candidates(&mut inst, offset, true)
}

#[derive(Clone, Copy)]
enum CandidateGuessRefusal {
    Lookup(oxpinyin::conversion::EngineError),
}

/// Emit a refused lookup's diagnostic after its instance view is gone.
fn candidate_guess_answer(result: Result<bool, CandidateGuessRefusal>) -> bool {
    match result {
        Ok(answer) => answer,
        Err(CandidateGuessRefusal::Lookup(error)) => {
            refuse_lookup_gram("zhuyin_guess_candidates", &error);
            false
        }
    }
}

/// The shared candidate-build shell over the engine's `candidates_at` /
/// `candidates_ending_at` / cached candidate list.
fn guess_candidates(
    inst: &mut crate::state::CapiInstanceMut<'_>,
    offset: usize,
    before_cursor: bool,
) -> bool {
    let outcome = guess_candidates_result(inst, offset, before_cursor);
    candidate_guess_answer(outcome)
}

/// The candidate window of one guess, searched on this call: the spans
/// ending at `session_offset` before the cursor, the spans starting at it
/// after the cursor. A refused lookup clears the published rows; an error
/// the pin asserts on aborts.
fn lookup_window(
    inst: &mut crate::state::CapiInstanceMut<'_>,
    normalized: usize,
    before_cursor: bool,
) -> Result<oxpinyin::editor::CandidateLookup, CandidateGuessRefusal> {
    let lookup = match inst
        .core
        .lookup_zhuyin_candidates(normalized, before_cursor)
    {
        Ok(lookup) => lookup,
        // The engine terminates where the pin's toned-initial and
        // short-total asserts fire during the guess; the Kyoto Cabinet
        // read that fails after its size check still arrives here.
        Err(oxpinyin::conversion::EngineError::ReadAfterCheck) => std::process::abort(),
        Err(
            error @ (oxpinyin::conversion::EngineError::LookupOffsetOutOfRange { .. }
            | oxpinyin::conversion::EngineError::Failure
            | oxpinyin::conversion::EngineError::ZeroKeyOffsetCheck
            | oxpinyin::conversion::EngineError::PinAssert
            | oxpinyin::conversion::EngineError::UnsafeTrainingPredecessor
            | oxpinyin::conversion::EngineError::TrainingAbort
            | oxpinyin::conversion::EngineError::UnsafeLookupPredecessor
            | oxpinyin::conversion::EngineError::UserModel),
        ) => {
            inst.state.candidates.clear();
            return Err(CandidateGuessRefusal::Lookup(error));
        }
    };
    Ok(lookup)
}

fn guess_candidates_result(
    inst: &mut crate::state::CapiInstanceMut<'_>,
    offset: usize,
    before_cursor: bool,
) -> Result<bool, CandidateGuessRefusal> {
    // Both candidate exports free their rows before any check, leaving
    // sentence results intact (074a2219, zhuyin.cpp:1468-1471,1548-1551),
    // so every refusal below leaves an empty list.
    inst.state.candidates.clear();
    if !inst.core.zhuyin_matrix_has_keys() {
        return Ok(false);
    }
    if !inst.core.is_composing() {
        return Ok(false);
    }
    // `zhuyin.cpp`'s `_check_offset` asserts `zero_key != key` on the column
    // before the offset (`:1441-1456`, via `:1495` and `:1558`), and
    // `get_column_size` asserts past the matrix (`phonetic_key_matrix.h:103`;
    // register row 66).
    let normalized = inst
        .core
        .abi_candidate_offset(offset, oxpinyin::abi::Law::Zhuyin)
        .unwrap_or_else(|_| std::process::abort());
    let lookup = lookup_window(inst, normalized, before_cursor)?;
    let session_offset = lookup.session_offset;
    let sentence_rows_only = lookup.sentence_rows_only;
    let window_owned = lookup.window;
    // Every snapshot row below carries its own span in this window, which a
    // later `zhuyin_choose_candidate` selects; the window's storage then
    // goes back to the session.
    let window_anchor = if before_cursor {
        oxpinyin::abi::BEFORE_CURSOR_ANCHOR
    } else {
        session_offset
    };
    let before_end = if before_cursor {
        Some(normalized)
    } else {
        None
    };
    crate::candidates::snapshot_candidates(
        inst,
        &window_owned,
        before_cursor,
        before_end,
        window_anchor,
        sentence_rows_only,
    );
    inst.core.publish_window(window_owned);
    // The pin answers `true` for a valid lookup into a non-empty matrix
    // even when no candidate spans the offset (074a2219,
    // zhuyin.cpp:1460-1551). The empty matrix was refused above.
    Ok(true)
}

#[cfg(test)]
mod tests;
