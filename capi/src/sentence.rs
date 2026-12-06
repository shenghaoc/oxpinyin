//! Sentence decoding, result text, and candidates for parsed input.
//!
//! [`pinyin_guess_candidates`] builds the list. [`crate::candidates`] reads,
//! selects, and trains its rows. [`crate::predict`] builds prediction lists;
//! [`pinyin_guess_predicted_candidates_with_punctuations`] adds punctuation.

use std::os::raw::c_char;

use crate::ffi::{borrow_or_return, write_if_nonnull};
use crate::state::{instance_mut, instance_ref};
use crate::types::{GUint, PinyinInstance};

// pinyin.cpp:1372-1387, pinyin.cpp:2295-2296, pinyin.cpp:2700.
/// Guess a sentence from saved pinyin keys.
///
/// # C signature
/// ```c
/// bool pinyin_guess_sentence(pinyin_instance_t * instance);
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
pub unsafe extern "C" fn pinyin_guess_sentence(instance: *mut PinyinInstance) -> bool {
    let mut inst = borrow_or_return!(instance, instance_mut, false);
    // `get_nbest_match` answers `false` before it clears anything when the
    // matrix has no step (`0 == nstep`, `phonetic_lookup.h:743-745`), and
    // `fill_matrix` leaves the matrix empty for a parse without keys
    // (`phonetic_key_matrix.cpp:34-38`): `"'"` and `"!"` consume a byte or
    // none and place nothing.
    match inst.core.guess_sentence() {
        Ok(found) => found,
        Err(error) => refuse_lookup(
            "pinyin_guess_sentence",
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

// pinyin.cpp:1389-1424, pinyin.cpp:1426-1441.
/// Guess a sentence seeded with prefix tokens.
///
/// # C signature
/// ```c
/// bool pinyin_guess_sentence_with_prefix(pinyin_instance_t * instance,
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
pub unsafe extern "C" fn pinyin_guess_sentence_with_prefix(
    instance: *mut PinyinInstance,
    prefix: *const c_char,
) -> bool {
    let mut inst = borrow_or_return!(instance, instance_mut, false);
    // `m_prefixes` becomes `[sentence_start]` and the prefix adds what it
    // converts to (`pinyin.cpp:1431-1434`); `None` adds nothing.
    let prefix = crate::ffi::prefix_text(
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(prefix) },
    );
    // `_compute_prefixes` reduces each tail substring's search with the
    // validating `reduce_tokens` (`pinyin.cpp:1415`), which asserts on more
    // than four tokens (`phrase_large_table3.h:95`) before the guess.
    match inst.core.guess_sentence_with_prefix(prefix.as_ref()) {
        Ok(found) => found,
        Err(error) => refuse_lookup(
            "pinyin_guess_sentence_with_prefix",
            error == oxpinyin::editor::GuessError::PartialBigram,
        ),
    }
}

// pinyin.cpp:2454-2498.
/// Guess predicted candidates with punctuations after a prefix.
///
/// # C signature
/// ```c
/// bool pinyin_guess_predicted_candidates_with_punctuations(
///     pinyin_instance_t * instance, const char * prefix);
/// ```
///
/// Replace the candidate list using phrase-table suffixes of the prefix. Prepend matching
/// punctuation. A prefix with no matching suffix still returns true. A null instance or refused
/// user-bigram lookup returns false. Supply a prefix that remains valid when the old candidate
/// list is cleared (`pinyin.cpp:2420-2426,2459`).
///
/// # Aborts
///
/// A suffix of the prefix that resolves to more than four tokens aborts (`phrase_large_table3.h:95`).
/// Scoring a predicted bigram candidate aborts if the live phrase-index total frequency is zero
/// (`pinyin.cpp:1855-1859,2456-2459`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `prefix` is a
/// string. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_guess_predicted_candidates_with_punctuations(
    instance: *mut PinyinInstance,
    prefix: *const c_char,
) -> bool {
    let mut inst = borrow_or_return!(instance, instance_mut, false);
    // The nested prediction's aliased-prefix outcome leaves no prefix, so
    // no punctuation is prepended, and the pin answers `true`
    // (`pinyin.cpp:2459-2498`).
    if crate::predict::clear_borrowed_prefix(&mut inst, prefix) {
        return true;
    }
    let prefix = crate::ffi::prefix_text(
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(prefix) },
    );
    let outcome = inst.core.guess_predicted_with_punctuations(prefix.as_ref());
    crate::predict::prediction_answer(outcome)
}

/// Get the decoded text of n-best row `index`.
///
/// # C signature
/// ```c
/// bool pinyin_get_sentence(pinyin_instance_t * instance,
///                          guint8 index,
///                          char ** sentence);
/// ```
///
/// A null `instance` or an empty n-best result returns `false` without
/// writing. The pin checks for empty results at `pinyin.cpp:1470-1471`.
///
/// If the row exists, the function returns `true`. A null `sentence`
/// skips the write. Otherwise, the function writes the decoded string to
/// `*sentence`, or null if no phrase converts. The caller frees a non-null
/// string with `g_free` (`pinyin.cpp:1463-1482`, `lookup/lookup.cpp:27-70`).
///
/// # Aborts
///
/// The process aborts when `index > 0`, at least one n-best row exists, and
/// no row exists at `index` (`pinyin.cpp:1474`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle and `sentence` is an
/// out-parameter. The serial-calls rule applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_get_sentence(
    instance: *mut PinyinInstance,
    index: u8,
    sentence: *mut *mut c_char,
) -> bool {
    let inst = borrow_or_return!(instance, instance_ref, false);
    // The pin answers from `m_nbest_results` alone: with no row — no
    // `pinyin_guess_sentence` since the last reset — it returns `false`
    // and leaves `*sentence` untouched (`pinyin.cpp:1470-1471`); past the
    // rows it asserts (`:1474`). The raw preedit is never an answer.
    if !inst.core.sentence_lookup_active() {
        return false;
    }
    // Register row 10: the library asserts at `pinyin.cpp:1474` on an index
    // past the rows.
    inst.core.sentence_phrases(index).is_some_and(|phrases| {
        // The allocator's result, NULL where the pin's would be; the
        // answer is `true` (`lookup.cpp:69`).
        // SAFETY: The entry point guarantees Out-parameters: a non-NULL sentence destination is aligned
        // and writable without conflicting with live borrows, including the phrase inputs. Its
        // contents need not be initialized.
        write_if_nonnull!(sentence, crate::ffi::sentence_text(phrases));
        true
    })
}

// pinyin.cpp:3193-3241, pinyin.cpp:3147.
/// Get the character offset within `phrase` for a lookup byte offset.
///
/// # C signature
/// ```c
/// bool pinyin_get_character_offset(pinyin_instance_t * instance,
///                                  const char * phrase,
///                                  size_t offset,
///                                  size_t * length);
/// ```
///
/// Write the number of characters consumed along a key path through the supplied phrase. Early
/// failure, including an empty matrix or a phrase character without a token, leaves the output
/// untouched. A walk that runs but finds no matching path writes zero and returns false.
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
pub unsafe extern "C" fn pinyin_get_character_offset(
    instance: *mut PinyinInstance,
    phrase: *const c_char,
    offset: usize,
    length: *mut usize,
) -> bool {
    let inst = borrow_or_return!(instance, instance_ref, false);
    let text = crate::ffi::utf8_to_ucs4(
        // SAFETY: Strings guarantees valid, unchanged storage.
        // The borrow ends in this statement.
        unsafe { crate::ffi::borrow_c_string(phrase) },
    )
    .unwrap_or_default();
    let char_count = match inst
        .core
        .character_offset(&text, oxpinyin::input::Column::new(offset))
    {
        Ok(char_count) => char_count,
        // The walk's own `false` still stores the length it reached
        // (`*plength = length`, `pinyin.cpp:3238`); the earlier returns (no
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

/// Guess candidates at the given offset with sort option.
///
/// # C signature
/// ```c
/// bool pinyin_guess_candidates(pinyin_instance_t * instance,
///                              size_t offset,
///                              guint sort_option);
/// ```
///
/// The caller `offset` may sit one position past the zero-`ChewingKey` `'`
/// separator run (ibus-libpinyin ≥ 1.16.1 passes the raw begin of the next
/// key rest, issue #570). libpinyin@dbff264 normalizes it back to the first
/// byte of that run and validates the normalized offset —
/// `validate_lookup_offset` runs that law in
/// the active parse mode's own coordinates: the full walk where `'` is a
/// zero-key separator (plain full pinyin, Luoma/secondary-zhuyin), the
/// range refusal alone where a composition cannot hold one (double pinyin,
/// the zhuyin keyboards — there `'` is out of scheme or a content symbol).
/// The leading-run shape empties the snapshot and returns `false`.
///
/// The normalized caller offset selects the lookup window for this call.
/// The composition offset stays fixed during the lookup. Pass the original
/// `offset` to [`crate::candidates::pinyin_choose_candidate`] to select a row from this
/// lookup.
///
/// When `SORT_WITHOUT_SENTENCE_CANDIDATE`
/// is clear, rows from [`pinyin_guess_sentence`] appear at the head as
/// `NBEST_MATCH_CANDIDATE` entries with their tail rank. Setting the bit
/// skips that prepend (`pinyin.cpp:2295-2296`). A phrase row with the same
/// text as a skipped sentence can then survive deduplication
/// (`pinyin.cpp:2298-2300`, issue #582). Clearing
/// `SORT_WITHOUT_LONGER_CANDIDATE` allows the lookup to prepend a
/// `LONGER_CANDIDATE` row when it finds a longer suggestion
/// (`pinyin.cpp:1870-1932`, `:2292-2293`). The `SORT_BY_*` bits determine
/// list order (`pinyin.cpp:1678-1709`).
///
/// # Aborts
///
/// An offset two or more past the reserved slot aborts at the matrix offset check
/// (`pinyin.cpp:2163–2171`, `phonetic_key_matrix.h:103`).
///
/// # Safety
///
/// Under the [crate-level rules](crate#safety): `instance` is a handle. The serial-calls rule
/// applies.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pinyin_guess_candidates(
    instance: *mut PinyinInstance,
    offset: usize,
    sort_option: GUint,
) -> bool {
    let mut inst = borrow_or_return!(instance, instance_mut, false);
    // Each row of the re-anchored window has its own span. A later
    // `pinyin_choose_candidate` selects the row's span, as the pin's reads
    // `m_begin` and `m_end` off the row.
    match inst.core.guess_candidates(
        oxpinyin::input::Column::new(offset),
        oxpinyin::editor::SortOptions::from_bits_retain(sort_option),
    ) {
        Ok(answer) => answer,
        // Register row 98: the DYNAMIC_ADJUST merge or read of the previous
        // token's grams reads past a partial value (class (b), one warning;
        // `pinyin.cpp:2214`, `:1848-1849`). The leading-separator refusal
        // keeps its silent `false`.
        Err(error) => refuse_lookup(
            "pinyin_guess_candidates",
            error == oxpinyin::editor::CandidatesError::PartialBigram,
        ),
    }
}

#[cfg(test)]
mod tests;
