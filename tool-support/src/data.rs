//! Data adapters for the standalone lookup, table, and training commands.

use oxpinyin::__internal::data::chunk_format::chunk_checksum;
use oxpinyin::__internal::data::phrase_library::{LibraryError, PhraseLibrary};
use oxpinyin::__internal::data::{
    BigramTable, DictError, PhraseLibraries, SystemTables, TableError,
};
use oxpinyin::__internal::single_gram::{SingleGramRecord, get_total_freq, retrieve_all};
use oxpinyin::__internal::store::{
    AccessMode, DefaultStore, RawReadStore, StoreError, SystemAttachment, WriteStore,
};
use oxpinyin::__internal::{
    ChewingTable, ChunkLoadError, DefaultDbm, LibraryBytes, PhraseTable, RawChewingDbm,
    is_complete, load_chunk, visit_matching_items,
};
use oxpinyin::input::PhoneticKey;
use std::path::Path;

fn open_tree(path: &Path) -> Result<ChewingTable, DictError> {
    let store = DefaultStore::open_read_only(path).map_err(TableError::from)?;
    Ok(ChewingTable::new(RawChewingDbm::new(store)))
}

fn open_phrase_table(path: &Path) -> Result<PhraseTable, DictError> {
    let store = DefaultStore::open_read_only(path).map_err(TableError::from)?;
    Ok(PhraseTable::new(RawChewingDbm::new(store)))
}

// ── the phrase DBM alone ─────────────────────────────────────────

/// The phrase DBM alone (`phrase_index.bin`), as
/// `FacadePhraseTable3::load` opens it for the segmentation utilities:
/// no pinyin DBM and no phrase libraries.
///
/// [`Self::search_ucs4`] answers `FacadePhraseTable3::search`'s presence
/// bit — `None` is "no key" (no `SEARCH_CONTINUED`), `Some` is "key
/// present" — and the stored token bytes as the pin iterates them
/// (`floor(len / 4)` tokens; a trailing partial word is not a token).
/// `SEARCH_OK` and the library filter stay with the caller: it owns the
/// loaded-library set.
pub struct PhraseIndexTable {
    phrase: PhraseTable,
}

impl PhraseIndexTable {
    /// Opens `phrase_index.bin` read-only.
    ///
    /// # Errors
    ///
    /// Returns [`DictError`] when the backend cannot open the file.
    pub fn open(phrase_index: &Path) -> Result<Self, DictError> {
        Ok(Self {
            phrase: open_phrase_table(phrase_index)?,
        })
    }

    /// `PhraseLargeTable3::search`: `None` when the key is absent,
    /// `Some(tokens)` when it is present, empty for a continuation marker.
    #[must_use]
    pub fn search_ucs4(&self, words: &[u32]) -> Option<Vec<u32>> {
        if words.is_empty() {
            return None;
        }
        let key =
            oxpinyin::__internal::data::row_format::phrase_index::encode_ucs4_key_scalars(words);
        let value = self.phrase.present_key(&key)?;
        Some(
            value
                .as_chunks::<4>()
                .0
                .iter()
                .map(|word| u32::from_le_bytes(*word))
                .collect(),
        )
    }
}

// ── the pinyin DBM alone ─────────────────────────────────────────

/// The pinyin DBM alone (`pinyin_index.bin`): the `ChewingLargeTable2`
/// a caller needs when it has no phrase table. `eval_correction_rate`
/// opens `FacadeChewingTable2` and resolves every surviving token through
/// the loaded phrase libraries alone
/// (`utils/training/eval_correction_rate.cpp:143-163`).
///
/// [`Self::search`] answers the tokens whose stored pronunciation matches
/// the query, in stored order; [`Self::key_exists`] answers
/// `SEARCH_CONTINUED`.
pub struct PinyinIndexTable {
    pinyin: ChewingTable,
}

impl PinyinIndexTable {
    /// Opens `pinyin_index.bin` read-only.
    ///
    /// # Errors
    ///
    /// Returns [`DictError`] when the backend cannot open the file.
    pub fn open(pinyin_index: &Path) -> Result<Self, DictError> {
        Ok(Self {
            pinyin: open_tree(pinyin_index)?,
        })
    }

    /// `ChewingLargeTable2::search` without the caller's library filter:
    /// the matching records' tokens, empty when the index key is absent or
    /// no record matches.
    #[must_use]
    pub fn search(&self, keys: &[PhoneticKey]) -> Vec<u32> {
        self.pinyin.search(keys)
    }

    /// `SEARCH_CONTINUED`: whether the query's index key exists.
    #[must_use]
    pub fn key_exists(&self, keys: &[PhoneticKey]) -> bool {
        self.pinyin.key_exists(keys)
    }
}

/// SEARCH_CONTINUED after decoding a physical-matrix path, including
/// the pin search's malformed-row checks.
#[must_use]
pub fn system_key_exists(tables: &SystemTables, keys: &[PhoneticKey]) -> bool {
    tables.pinyin().search_continued(keys, &mut Vec::new()).0
}

/// Attach the one index read by a standalone pin lookup program.
/// The other table is transient and is never read by that program.
///
/// # Errors
/// Returns a native DBM construction error.
pub fn lookup_tables(path: &Path, phonetic: bool) -> Result<SystemTables, DictError> {
    // The pin's `attach` of the table asserts that Berkeley DB's `db_create` made
    // the handle.
    let created_site = if phonetic {
        "chewing_large_table2_bdb.cpp:88"
    } else {
        "phrase_large_table3_bdb.cpp:103"
    };
    let attached = DefaultDbm::attach(
        path,
        oxpinyin::__internal::store::DbmKind::Tree,
        created_site,
    )?;
    let empty = DefaultDbm::new(
        <DefaultStore as WriteStore>::create_in_memory()
            .map_err(|error| DictError::Table(error.into()))?,
    );
    let (pinyin, phrase) = if phonetic {
        (attached, empty)
    } else {
        (empty, attached)
    };
    Ok(SystemTables::new(
        ChewingTable::new(pinyin),
        PhraseTable::new(phrase),
        oxpinyin::__internal::data::LibrarySet::new(),
    ))
}

// ChewingLargeTable2::search, chewing_large_table2.cpp:161–174; SEARCH_CONTINUED is
// independent of the filtered tokens.
/// Returns whether a row was present for a nonempty query and its matching tokens in
/// stored order. A present empty prefix marker or a row with no matching readings still
/// reports presence.
#[must_use]
pub fn search_row(keys: &[PhoneticKey], value: Option<&[u8]>) -> (bool, Vec<u32>) {
    if keys.is_empty() {
        return (false, Vec::new());
    }
    let Some(value) = value else {
        return (false, Vec::new());
    };
    let mut tokens = Vec::new();
    visit_matching_items(keys, value, |token| tokens.push(token));
    (true, tokens)
}

/// Opens a bigram DBM lazily (no scan). libpinyin's `bigram.db` is
/// a KC **`HashDB`** / Tkrzw **`HashDBM`**, so the open goes through
/// `RawReadStore::open_hash_read_only`.
///
/// # Errors
///
/// Returns [`DictError`] when the file cannot be opened read-only.
pub fn open_bigram(path: &Path) -> Result<BigramTable, DictError> {
    let store = DefaultStore::open_hash_read_only(path).map_err(TableError::from)?;
    Ok(BigramTable::new(RawChewingDbm::new(store)))
}
/// Attaches the plain bigram hash with one native open.
///
/// # Errors
/// Returns an error that occurs before the native open.
///
/// # Panics
/// Panics where the pin asserts: Berkeley DB's `db_create` did not make the handle
/// (`ngram_bdb.cpp:117`).
#[expect(clippy::panic_in_result_fn, reason = "the pin asserts here")]
pub fn attach_bigram(path: &Path, access: AccessMode) -> Result<Option<DefaultStore>, StoreError> {
    let attached = SystemAttachment::attach_bigram(path, access);
    assert!(
        !matches!(attached, Err(StoreError::HandleNotCreated)),
        "the pin asserts at ngram_bdb.cpp:117"
    );
    match attached? {
        SystemAttachment::Open(store) => Ok(Some(store)),
        SystemAttachment::Unopened => Ok(None),
    }
}

/// Read and validate a utility chunk through `MemoryChunk::load`'s calls.
///
/// # Errors
/// Returns a read, checksum, or layout error: the pin's `false`, which includes a file
/// shorter than its header (`memory_chunk.h:426-429` at 074a2219).
///
/// # Panics
/// Panics where the pin asserts: a failed read of a header word (`memory_chunk.h:434`,
/// `:438`), as for a directory.
pub fn load_heap(path: &Path) -> Result<PhraseLibrary, LibraryError> {
    let loaded = load_chunk(path).map_err(|error| match error {
        // Not reached: this load asserts at the failed read of a header word.
        ChunkLoadError::Header => std::process::abort(),
        ChunkLoadError::Io(error) => LibraryError::Io(error),
        ChunkLoadError::ShortHeader => LibraryError::Format("chunk shorter than its header".into()),
    })?;
    let payload = loaded
        .finish(chunk_checksum)
        .ok_or_else(|| LibraryError::Format("chunk checksum mismatch".into()))?;
    library_from_payload(payload)
}

/// Constructs a library from an owned chunk payload. A missing first
/// separator or a wrong separator byte leaves a library with no accessible
/// items and the stored total, or zero if the total is unavailable.
///
/// # Errors
/// Returns an error for an out-of-bounds later separator, sections out of
/// order, or an offset array without a whole number of entries.
pub fn library_from_payload(payload: Vec<u8>) -> Result<PhraseLibrary, LibraryError> {
    let len = payload.len();
    PhraseLibrary::from_bytes(LibraryBytes::from(payload), 0..len, None)
}

/// Compares two equal-length key sequences by initial, then middle and final, then tone,
/// each part over the whole sequence before the next.
#[must_use]
pub fn exact_compare2(lhs: &[PhoneticKey], rhs: &[PhoneticKey]) -> std::cmp::Ordering {
    let by = |part: fn(&PhoneticKey) -> (u8, u8)| lhs.iter().map(part).cmp(rhs.iter().map(part));
    by(|key| (key.initial, 0))
        .then_with(|| by(|key| (key.middle, key.final_)))
        .then_with(|| by(|key| (key.tone, 0)))
}

/// Decodes a `SingleGram` blob into `(total_freq, records)`.
///
/// Returns `None` for a short total or a partial 8-byte record.
#[must_use]
pub fn decode_single_gram(bytes: &[u8]) -> Option<(u32, Vec<SingleGramRecord>)> {
    if !is_complete(bytes) {
        return None;
    }
    Some((get_total_freq(bytes)?, retrieve_all(bytes).collect()))
}

/// Loads and installs one heap-backed phrase library.
///
/// # Errors
/// Returns read, checksum, layout, and out-of-range library errors.
pub fn load_heap_library(
    libraries: &mut PhraseLibraries,
    nibble: u8,
    path: &Path,
) -> Result<bool, LibraryError> {
    let library = load_heap(path)?;
    if nibble >= 16 {
        return Err(LibraryError::Format("library nibble out of range".into()));
    }
    libraries.insert_mapping(nibble, path.to_path_buf(), library);
    Ok(true)
}

/// Encodes the phrase-index token row in stored order.
#[must_use]
pub fn encode_tokens(tokens: &[u32]) -> Vec<u8> {
    tokens
        .iter()
        .flat_map(|token| token.to_le_bytes())
        .collect()
}

#[cfg(test)]
mod tests;
