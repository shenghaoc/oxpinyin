//! Sentence guessing, text retrieval, and candidate generation.
//!
//! [`zhuyin_guess_sentence`] and [`zhuyin_guess_sentence_with_prefix`]
//! decode the parsed input. [`zhuyin_get_sentence`] retrieves sentence text,
//! and [`zhuyin_get_character_offset`] maps a cursor to a character offset.
//! [`zhuyin_guess_candidates_before_cursor`] and
//! [`zhuyin_guess_candidates_after_cursor`] build candidate lists.
//! Inspect and select their rows through [`crate::candidates`].

use std::os::raw::c_char;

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
    match inst.core.guess_sentence() {
        Ok(found) => found,
        Err(error) => refuse_lookup(
            "zhuyin_guess_sentence",
            error == oxpinyin::editor::GuessError::PartialBigram,
        ),
    }
}

/// Answers a refused lookup with `false`. A lookup that would read past a
/// predecessor's system or user bigram value (`partial_bigram`) logs one warning first.
pub(crate) fn refuse_lookup(name: &str, partial_bigram: bool) -> bool {
    if partial_bigram {
        crate::ffi::log_warning(&format!(
            "{name}: a bigram value would be read past its end (upstream reads past it)"
        ));
    }
    false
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
    match inst.core.guess_sentence_with_prefix(prefix.as_ref()) {
        Ok(found) => found,
        Err(error) => refuse_lookup(
            "zhuyin_guess_sentence_with_prefix",
            error == oxpinyin::editor::GuessError::PartialBigram,
        ),
    }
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
    inst.core
        .sentence_phrases(0)
        .map(|phrases| {
            // The allocator's result, NULL where the pin's would be; the
            // answer is `true` (`lookup.cpp:69`).
            // SAFETY: The entry point guarantees Out-parameters: a non-NULL sentence destination is aligned
            // and writable without conflicting with live borrows, including the phrase inputs. Its
            // contents need not be initialized.
            write_if_nonnull!(sentence, crate::ffi::sentence_text(phrases));
        })
        .is_some()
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
    let text = oxpinyin::abi::utf8_to_ucs4(
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(phrase) },
    )
    .unwrap_or_default();
    let char_count = match inst
        .core
        .character_offset(&text, oxpinyin::input::Column::from_abi(offset))
    {
        Ok(char_count) => char_count,
        // The walk's own `false` still stores the length it reached
        // (`*plength = length`, `zhuyin.cpp:2192`); the earlier returns (no
        // keys, empty phrase, a character without a token) leave it
        // untouched.
        Err(oxpinyin::editor::CharacterOffsetError::NoPath) => {
            write_if_nonnull!(length, 0);
            return false;
        }
        Err(oxpinyin::editor::CharacterOffsetError::Refused) => return false,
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

/// Emit a refused lookup's diagnostic after its instance view is gone.
fn candidate_guess_answer(result: Result<bool, oxpinyin::editor::CandidatesError>) -> bool {
    match result {
        Ok(answer) => answer,
        Err(error) => refuse_lookup(
            "zhuyin_guess_candidates",
            error == oxpinyin::editor::CandidatesError::PartialBigram,
        ),
    }
}

/// The shared candidate-build shell over the engine's `candidates_at` /
/// `candidates_ending_at` / cached candidate list.
fn guess_candidates(
    inst: &mut crate::state::CapiInstanceMut<'_>,
    offset: usize,
    before_cursor: bool,
) -> bool {
    // Every row carries its own span, which a later `zhuyin_choose_candidate`
    // selects.
    candidate_guess_answer(
        inst.core
            .guess_candidates(oxpinyin::input::Column::from_abi(offset), before_cursor),
    )
}

#[cfg(test)]
mod tests;
