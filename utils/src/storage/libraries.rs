//! The `SYSTEM_FILE` libraries of `table.conf`, as
//! `FacadePhraseIndex` loads and stores them (`utils/utils_helper.h:73-145`,
//! `src/storage/phrase_index.cpp` at libpinyin 074a2219).
//!
//! `load_phrase_index` loads each `SYSTEM_FILE` row's `m_system_filename`
//! in sub-index order; a chunk that does not load writes
//! `load %s failed!` and ends the program. `save_phrase_index` stores the
//! same rows with `SubPhraseIndex::store`, whose bytes
//! [`oxpinyin::__internal::data::phrase_library::build_chunk`] emits.

use crate::utils_helper::TableSet;
use core::ffi::c_int;
use std::collections::BTreeMap;
use std::ffi::CString;
use std::path::Path;

use oxpinyin::__internal::data::FileType;
use oxpinyin::__internal::data::TableConf;
use oxpinyin::__internal::data::chunk_format::chunk_checksum;
use oxpinyin::__internal::data::phrase_library::{PhraseItemView, PhraseLibrary, build_chunk};
use oxpinyin::dictionary::PHRASE_MASK;

use oxpinyin::__internal::vocab::phrase_index_library_index;
use oxpinyin_tool_support::input as tool;

use crate::storage::name_c_string;
use crate::utils_helper::{
    SystemLibraryError, load_library_rows, save_and_reload_library, tag_token_text,
};

/// One loaded library: its `SYSTEM_FILE` name and resident items in
/// ascending slot order.
pub(crate) struct Library {
    /// `m_system_filename`, the cwd-relative chunk the pin opens.
    pub name: CString,
    /// Slot → item, `compact()` order.
    pub items: BTreeMap<u32, oxpinyin::__internal::data::phrase_library::ChunkItem>,
    /// `SubPhraseIndex::get_range`'s end (`src/storage/phrase_index.cpp:624-645`):
    /// the offset count with trailing zeros trimmed, at least 1.
    pub range_end: u32,
    /// `SubPhraseIndex::m_total_freq`, the stored header value the pin
    /// keeps and adjusts.
    pub total: u32,
}

impl Library {
    /// The complete `MemoryChunk` file `SubPhraseIndex::store` writes.
    pub(crate) fn chunk(&self) -> Vec<u8> {
        let items: Vec<_> = self
            .items
            .iter()
            .map(|(&slot, item)| (slot, item))
            .collect();
        let mut file = build_chunk(&items).unwrap_or_else(|| tool::abort());
        // `SubPhraseIndex::store` writes the resident `m_total_freq`, which
        // equals the item sum for every compacted chunk; keep the stored
        // value if a foreign chunk's header disagrees.
        if u32::from_le_bytes([file[8], file[9], file[10], file[11]]) != self.total {
            file[8..12].copy_from_slice(&self.total.to_le_bytes());
            let checksum = chunk_checksum(&file[8..]);
            file[4..8].copy_from_slice(&checksum.to_le_bytes());
        }
        file
    }
}

/// The sixteen sub-index slots' loaded libraries.
pub(crate) struct Libraries {
    by_index: [Option<Library>; 16],
    /// Facade total, which excludes the initial total of a refused layout.
    total: u32,
}

impl Libraries {
    /// `load_phrase_index(phrase_files, phrase_index)`: every `SYSTEM_FILE`
    /// default row, in sub-index order, with a failed load ending the
    /// program at `ENOENT`.
    pub(crate) fn load(conf: &TableConf) -> Self {
        Self::load_rows(
            conf,
            TableSet::Default,
            &[FileType::SystemFile],
            tool::ENOENT,
        )
    }

    /// The pin's library loop over one `pinyin_table_info_t` array
    /// (default or tables), keeping the rows whose type is in `types`.
    ///
    /// `gen_unigram`'s `generate_unigram` loads both `SYSTEM_FILE` and
    /// `DICTIONARY` rows of the array it is handed
    /// (`utils/training/gen_unigram.cpp:41-70`), and `gen_deleted_ngram`
    /// ends a failed load at `ENODATA` (`gen_deleted_ngram.cpp:72-73`)
    /// where `gen_ngram` uses `ENOENT` (`gen_ngram.cpp:71-72`). Every
    /// other site is `load_phrase_index` over the default `SYSTEM_FILE`
    /// rows (`utils/utils_helper.h:73-95`).
    pub(crate) fn load_rows(
        conf: &TableConf,
        tables: TableSet,
        types: &[FileType],
        failure_status: c_int,
    ) -> Self {
        let mut by_index: [Option<Library>; 16] = Default::default();
        let mut total = 0_u32;
        let loaded = load_library_rows(conf, tables, types, |index, name| {
            let c_name = name_c_string(name.as_ref());
            let library = oxpinyin_tool_support::data::load_heap(Path::new(name.as_ref()))?;
            if !library.is_layout_failed() {
                total = total.wrapping_add(library.total_freq());
            }
            let Some(items) = items_of(&library) else {
                tool::abort();
            };
            by_index[usize::from(index)] = Some(Library {
                name: c_name.unwrap_or_default(),
                items,
                range_end: library.token_range().end,
                total: library.total_freq(),
            });
            Ok(())
        });
        match loaded {
            Ok(()) => {}
            // `MemoryChunk::load(NULL)` in the pin.
            Err(SystemLibraryError::MissingName) => tool::abort(),
            // `chunk.load(binfile)` answered false, which includes a file shorter
            // than its header (`memory_chunk.h:426-429`): `load %s failed!` and
            // the exit of the utility (`gen_unigram.cpp:54-57`,
            // `gen_deleted_ngram.cpp:72-73`, `gen_ngram.cpp:71-72`). A header word
            // that cannot be read asserts in the load (`memory_chunk.h:434`, `:438`).
            Err(SystemLibraryError::Chunk(name)) => {
                let c_name = name_c_string(name.as_ref());
                tool::storage::report_load_failed(c_name.as_deref());
                tool::exit(failure_status);
            }
        }
        Self { by_index, total }
    }

    /// `FacadePhraseIndex::get_phrase_index_total_freq`
    /// (`src/storage/phrase_index.cpp:237-248`): the loaded libraries'
    /// stored totals added as each one loads, a `guint32` that wraps.
    pub(crate) fn total_freq(&self) -> u32 {
        self.total
    }

    /// `FacadePhraseIndex::add_unigram_frequency`
    /// (`src/storage/phrase_index.h:617-625`,
    /// `phrase_index.cpp:150-178`).
    pub(crate) fn add_unigram(&mut self, token: u32, delta: u32) {
        let Some(library) = self.by_index[usize::from(phrase_index_library_index(token))].as_mut()
        else {
            return;
        };
        self.total = self.total.wrapping_add(delta);
        let slot = token & PHRASE_MASK;
        let Some(item) = library.items.get_mut(&slot) else {
            return;
        };
        // `protect total_freq overflow`.
        if delta > 0 && library.total > library.total.wrapping_add(delta) {
            return;
        }
        item.unigram = item.unigram.wrapping_add(delta);
        library.total = library.total.wrapping_add(delta);
    }

    /// `generate_unigram`'s range walk (`utils/training/gen_unigram.cpp:62-69`):
    /// `SubPhraseIndex::add_unigram_frequency(token, 1)` for every token of
    /// `get_range`'s `[range_begin, range_end)`, which is `1` up to the
    /// last resident slot — exactly the resident items.
    pub(crate) fn add_unigram_to_every_item(&mut self) {
        for library in self.by_index.iter_mut().flatten() {
            // The facade adds one for every token in the range, including gaps.
            let range_count = library.items.keys().next_back().copied().unwrap_or(0);
            self.total = self.total.wrapping_add(range_count);
            // `protect total_freq overflow`: once the stored total cannot
            // take another unit every remaining call returns the same
            // overflow without changing anything.
            for item in library.items.values_mut() {
                if library.total > library.total.wrapping_add(1) {
                    break;
                }
                item.unigram = item.unigram.wrapping_add(1);
                library.total = library.total.wrapping_add(1);
            }
        }
    }

    /// The library loaded in sub-index slot `index`.
    pub(crate) fn by_library(&self, index: u8) -> Option<&Library> {
        self.by_index.get(usize::from(index))?.as_ref()
    }

    /// `FacadePhraseIndex::get_phrase_item`: `None` is
    /// `ERROR_NO_ITEM`/`ERROR_NO_SUB_PHRASE_INDEX`.
    pub(crate) fn item(
        &self,
        token: u32,
    ) -> Option<&oxpinyin::__internal::data::phrase_library::ChunkItem> {
        self.by_index[usize::from(phrase_index_library_index(token))]
            .as_ref()?
            .items
            .get(&(token & PHRASE_MASK))
    }

    /// `save_phrase_index(phrase_files, phrase_index)`: every `SYSTEM_FILE`
    /// row's chunk, overwritten with `MemoryChunk::save`. A save failure is
    /// the pin's `save %s failed.` and `exit(ENOENT)`.
    pub(crate) fn save(&mut self, conf: &TableConf) {
        self.save_rows(conf, TableSet::Default, FileType::SystemFile);
    }

    /// The store loop of `save_phrase_index` (`utils/utils_helper.h:97-120`)
    /// or `save_dictionary` (`:122-145`) over one table array: every row of
    /// `file_type`, in sub-index order.
    pub(crate) fn save_rows(&mut self, conf: &TableConf, tables: TableSet, file_type: FileType) {
        for index in 0..16_u8 {
            let row = tables.row(conf, index);
            let Some(row) = row else {
                continue;
            };
            if row.file_type != file_type {
                continue;
            }
            let Some(library) = &self.by_index[usize::from(index)] else {
                continue;
            };
            let name = library.name.clone();
            let old_total = library.total;
            let file = library.chunk();
            let reloaded = save_and_reload_library(&name, &file);
            let items = items_of(&reloaded).unwrap_or_else(|| tool::abort());
            self.total = self.total.wrapping_sub(old_total);
            if !reloaded.is_layout_failed() {
                self.total = self.total.wrapping_add(reloaded.total_freq());
            }
            self.by_index[usize::from(index)] = Some(Library {
                name,
                items,
                range_end: reloaded.token_range().end,
                total: reloaded.total_freq(),
            });
        }
    }
}

/// `taglib_token_to_string` (`src/storage/tag_utility.cpp:384-405`): the
/// phrase text of `token`, the special `"<start>"` for token 1, or `None`
/// after the pin's `error: unknown token:%d.` line.
pub(crate) fn token_to_string(libraries: &Libraries, token: u32) -> Option<CString> {
    let text = tag_token_text(
        token,
        phrase_index_library_index(token) == 0,
        |token| libraries.item(token),
        |item| Some(item.phrase.as_slice()),
        // The pin prints the `guint32` through `%d`; the cast keeps the
        // two's-complement value, as the sibling call sites do.
        |token| tool::storage::report_unknown_token(token as i32),
    )?;
    crate::segment::c_string(&text)
}

/// Every resident item of `library` as a writable chunk item.
pub(crate) fn items_of(
    library: &PhraseLibrary,
) -> Option<BTreeMap<u32, oxpinyin::__internal::data::phrase_library::ChunkItem>> {
    library
        .items()
        .map(|(slot, view)| Some((slot, item_of(&view)?)))
        .collect()
}

/// One loaded item as a chunk item.
fn item_of(
    view: &PhraseItemView<'_>,
) -> Option<oxpinyin::__internal::data::phrase_library::ChunkItem> {
    let phrase: Vec<u32> = view.phrase_codes().collect::<Option<_>>()?;
    let prons = view
        .pronunciations()
        .map(|pronunciation| {
            let keys: Vec<u16> = pronunciation
                .keys
                .as_chunks::<2>()
                .0
                .iter()
                .map(|bytes| u16::from_le_bytes(*bytes))
                .collect();
            (keys, pronunciation.freq)
        })
        .collect();
    Some(oxpinyin::__internal::data::phrase_library::ChunkItem {
        phrase,
        unigram: view.unigram(),
        prons,
    })
}

#[cfg(test)]
mod tests;
