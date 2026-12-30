//! Live context state: the option/scheme word shared by a context and
//! every instance it allocated, plus the context-level open/save laws.

use std::path::Path;

use crate::dictionary::user::MaskStop;
use crate::dictionary::user::{MaskLogs, UnigramAdd, UserStoreError};
use crate::dictionary::vocab::{GBK_DICTIONARY, PhraseToken, TSI_DICTIONARY};
use crate::editor::flavor::{Flavor, Live, Pinyin, Zhuyin};
use crate::editor::instance::{Instance, InstanceMut, InstanceRead};
use crate::editor::runtime::{FileType, OpenError, RemapStep, Runtime};
use crate::editor::session::Session;
use crate::input::OptionBits;
use crate::input::parser::{DoublePinyinScheme, FullPinyinScheme, ZhuyinScheme};

/// The `mask_out` answer for a fault of the user tables, where the pin's mask of them
/// ends (`pinyin.cpp:1228-1230`, `zhuyin.cpp:763-765`).
#[expect(clippy::panic_in_result_fn, reason = "the pin asserts here")]
fn mask_store_fault(error: &UserStoreError) -> Result<bool, MaskOutError> {
    // `get_all_items` on a key that is not a four-byte `phrase_token_t`.
    assert!(
        !matches!(error, UserStoreError::NonTokenUserBigramKey),
        "the pin asserts at ngram_bdb.cpp:199"
    );
    // `SingleGram::mask_out` reads `get_total_freq` of a value shorter than a
    // `guint32` (`ngram.cpp:80`).
    assert!(
        !matches!(error, UserStoreError::ShortUserBigramValue),
        "the pin asserts at memory_chunk.h:390"
    );
    // The mask removed every item of a gram whose total its items did not cover;
    // `get_length` asserts (from `Bigram::mask_out`, `ngram_bdb.cpp:243`).
    assert!(
        !matches!(error, UserStoreError::ResidualUserBigramGram),
        "the pin asserts at ngram.cpp:70"
    );
    match error {
        // `default: abort();` in the `switch` of the user table's mask on the key
        // length (`chewing_large_table2_bdb.cpp:529`).
        UserStoreError::OverlongIndexKey => std::process::abort(),
        // `SingleGram::mask_out` reads past a partial item tail (`ngram.cpp:76-86`).
        UserStoreError::PartialUserBigramTail => Err(MaskOutError::PartialBigram),
        // Not reached: the asserts above.
        UserStoreError::NonTokenUserBigramKey
        | UserStoreError::ShortUserBigramValue
        | UserStoreError::ResidualUserBigramGram => std::process::abort(),
        UserStoreError::Io(_)
        | UserStoreError::Store(_)
        | UserStoreError::InvalidPhrase
        | UserStoreError::Persistence
        | UserStoreError::SaveRemapFailed
        | UserStoreError::SaveTooLarge
        | UserStoreError::UnigramTotalOverflow
        | UserStoreError::LibraryLoop(_)
        | UserStoreError::TrainingSetFreqMiss
        | UserStoreError::UserReadingRemoval
        | UserStoreError::FailedUserBigramStore => Ok(false),
    }
}

/// Why [`Context::mask_out`] did not mask.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum MaskOutError {
    /// A user bigram value has a partial item tail under a key that the mask loads.
    #[error("a user bigram value has a partial item tail")]
    PartialBigram,
}

/// Why [`Context::load_addon_phrase_library`] did not load.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum AddonLoadError {
    /// The addon row names no chunk, and the directory in its place cannot be opened
    /// (Windows) or does not read as a chunk header. The pin dies of SIGSEGV on the
    /// empty chunk there.
    #[error("the addon row names no chunk")]
    NullChunk,
}

/// Why [`Context::add_unigram_frequency`] did not add the delta to an item: the pin's
/// `FALSE`, which collapses five error codes (`phrase_index.cpp:158-171`,
/// `phrase_index.h:632`).
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum AddUnigramError {
    /// No loaded library holds an item under the token: `ERROR_NO_SUB_PHRASE_INDEX` (the
    /// library is unloaded), `ERROR_OUT_OF_RANGE`, `ERROR_NO_ITEM` or
    /// `ERROR_FILE_CORRUPTION` (the library has no readable item at the slot).
    #[error("no loaded phrase library holds an item for the token")]
    NoItem,
    /// The library's `guint32` total cannot take the delta: `ERROR_INTEGER_OVERFLOW`. The
    /// item keeps its count.
    #[error("the unigram total of the library cannot take the delta")]
    TotalOverflow,
}

/// Something that an operation met and went on from. The pin's glue writes one line to
/// stderr for each (`pinyin.cpp`, `zhuyin.cpp`). The operation hands the event to the
/// caller's sink at the point where the pin writes its line, so a caller that writes
/// to the same stream keeps the pin's order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event<'a> {
    /// `MemoryChunk::mmap` refused a phrase-library file. The pin writes
    /// `mmap %s failed!` (`pinyin.cpp:256`, `:290`, `:956`, `:1265`; `zhuyin.cpp:200`,
    /// `:234`, `:589`, `:800`).
    MapFailed {
        /// The file.
        path: &'a Path,
    },
    /// A rename of a saved file failed. The pin writes `rename %s to %s failed.`
    /// (`pinyin.cpp:1061-1123`, `zhuyin.cpp:611-689`).
    RenameFailed {
        /// The `.tmp` file.
        from: &'a Path,
        /// The file that it was to replace.
        to: &'a Path,
    },
}

/// Why [`Context::save_user`] saved nothing or stopped.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum SaveError {
    /// The context has no user directory: the pin's `false` (`pinyin.cpp:1134-1135`,
    /// `zhuyin.cpp:549-550`).
    #[error("the context has no user directory")]
    NoUserDirectory,
    /// Nothing changed since the last save: the pin's `false` (`pinyin.cpp:1137-1138`).
    #[error("the profile is not modified")]
    NotModified,
    /// A loaded system library could not be mapped again
    /// ([register entry](https://github.com/shenghaoc/oxpinyin/blob/main/docs/findings/upstream-divergences.md#mmap-s-failed-a-system-library-the-pin-cannot-map-and-the-empty-chunk-it-dies-on-policy-row-76)).
    /// The save stopped there, and the profile stays modified.
    #[error("a system library could not be mapped again")]
    RemapFailed,
    /// A user chunk or journal copy reaches 2^31 bytes, where the pin's copy is unsafe
    /// ([register entry](https://github.com/shenghaoc/oxpinyin/blob/main/docs/findings/upstream-divergences.md#an-oversized-user-chunk-or-journal-bulk-save-policy-row-112)).
    /// The save stopped before the copy, and the profile stays modified.
    #[error("a file is too large to save")]
    TooLarge,
    /// The store could not encode or compact the profile.
    #[error("the user store failed")]
    Store,
}

/// A context of one library: the dictionaries, the language model, the user store,
/// the layered configuration, the option word and the schemes. A
/// [`Session`] borrows it with an [`Instance`] for each operation, so an instance
/// holds no context data.
///
/// A finished context stays readable: reads through its closed files miss, and the
/// in-memory user store stays as it was.
///
/// [`Self::finish`] performs the facade's fini without releasing storage:
/// the user store it opened makes the
/// fini-time `user.conf` write of the law it was opened under —
/// libpinyin lowers the open counter its init raised, libzhuyin writes
/// nothing. A context that is never
/// finalised, like a process that dies before its `pinyin_fini`, leaves the
/// raised counter on disk. Drop also finalises a store that was not explicitly
/// finished; a later drop never repeats the marker write.
pub struct Context<F: Flavor> {
    /// The shared concrete assembly and the context's sole user store;
    /// instances borrow it per operation. `pinyin_init` answers NULL when
    /// the system tables do not load (`pinyin.cpp:337-339`), so every
    /// context has one.
    pub(crate) runtime: Runtime,
    /// The option word. A session reads it for each operation, as the pin reads
    /// `context->m_options`.
    pub(crate) options: OptionBits,
    /// The schemes of the library's parsers.
    pub(crate) schemes: F::Schemes,
}

impl<F: Flavor> Context<F> {
    /// Borrow the context's user store for one read operation.
    #[cfg(test)]
    pub(crate) fn user_store(&self) -> &crate::dictionary::user::UserStore {
        self.runtime.user_store()
    }

    /// Borrow the sole learning-store owner for a write operation.
    #[cfg(test)]
    pub(crate) fn user_store_mut(&mut self) -> &mut crate::dictionary::user::UserStore {
        self.runtime.user_store_mut()
    }

    /// The scheme of the library's full-pinyin parser.
    #[must_use]
    pub fn full_scheme(&self) -> FullPinyinScheme {
        F::full_scheme(&self.schemes)
    }

    // pinyin_set_full_pinyin_scheme, pinyin.cpp:1149-1153; zhuyin_set_full_pinyin_scheme,
    // zhuyin.cpp:701-706. Both store the scheme in the context's full-pinyin parser.
    /// Selects the full-pinyin scheme.
    pub fn set_full_scheme(&mut self, scheme: FullPinyinScheme) {
        F::set_full_scheme(&mut self.schemes, scheme);
    }

    // pinyin_set_zhuyin_scheme, pinyin.cpp:1161-1192; zhuyin_set_chewing_scheme,
    // zhuyin.cpp:708-739.
    /// Selects the zhuyin scheme.
    ///
    /// # Aborts
    ///
    /// Aborts for [`ZhuyinScheme::StandardDvorak`], where the pin's
    /// `ZhuyinSimpleParser2::set_scheme` calls `abort()`
    /// (`zhuyin_parser2.cpp:291-295`). The argument test is the check: every other
    /// scheme is stored.
    pub fn set_zhuyin_scheme(&mut self, scheme: ZhuyinScheme) {
        if scheme == ZhuyinScheme::StandardDvorak {
            std::process::abort();
        }
        F::set_zhuyin_scheme(&mut self.schemes, scheme);
    }

    /// The option word and schemes as one operation reads them.
    pub(crate) fn live(&self) -> Live {
        F::live(self.options, &self.schemes)
    }

    /// Borrows `instance` with this context for one operation. Every instance operation
    /// is a method of the session.
    pub fn session<'a>(&'a mut self, instance: &'a mut Instance<F>) -> Session<'a, F> {
        Session {
            context: self,
            instance,
        }
    }

    /// Borrows `instance` with this context's phrase storage for a shared operation.
    #[must_use]
    pub(crate) fn read_instance<'a>(&'a self, instance: &'a Instance<F>) -> InstanceRead<'a> {
        instance.read(&self.runtime, self.live())
    }

    /// Borrows `instance` with this context's phrase storage for an operation that changes
    /// only the instance's composition.
    pub(crate) fn bind_instance<'a>(&'a self, instance: &'a mut Instance<F>) -> InstanceMut<'a> {
        instance.bind(&self.runtime, self.live())
    }

    /// Adds `delta` to the live unigram of `token`: the pin's
    /// `FacadePhraseIndex::add_unigram_frequency` (`phrase_index.h:628-635`).
    ///
    /// The pin adds `delta` to the total of the loaded libraries before the library
    /// answers (`phrase_index.h:633-634`), so [`Self::unigram_total`] may have advanced
    /// when this fails: a missing item and an overflow leave the delta in it. A token
    /// whose library has no sub-index fails first, with the total as it was
    /// (`phrase_index.h:631-632`).
    ///
    /// # Errors
    ///
    /// Returns [`AddUnigramError`] when the item takes no delta.
    pub fn add_unigram_frequency(
        &mut self,
        token: PhraseToken,
        delta: u32,
    ) -> Result<(), AddUnigramError> {
        match self.runtime.add_unigram_outcome(token, delta) {
            UnigramAdd::Accepted => Ok(()),
            UnigramAdd::Missing => Err(AddUnigramError::NoItem),
            UnigramAdd::Refused => Err(AddUnigramError::TotalOverflow),
        }
    }

    /// The total of the unigram frequencies of the loaded phrase libraries, with this
    /// session's changes to them and the deltas of [`Self::add_unigram_frequency`],
    /// wrapped at 32 bits: the pin's `get_phrase_index_total_freq`, which keeps one
    /// `guint32` and adds to it with no overflow check. Training, an import, a removal
    /// and loading or unloading a library change it.
    ///
    /// Candidate ranking divides by this total. While it is 0, a candidate guess that
    /// ranks a row it searched panics (`pinyin.cpp:1859`, `zhuyin.cpp:1261`), and so does
    /// a predicted guess that ranks a bigram row
    /// ([`Session::guess_predicted`](crate::editor::Session::guess_predicted)).
    #[must_use]
    pub fn unigram_total(&self) -> u64 {
        self.runtime.lm().amplified_total()
    }

    /// The file type of the phrase library row `index` of `table.conf`, or `None` for an
    /// index outside the sixteen libraries. [`Self::load_phrase_library`] panics for an
    /// index whose row is neither [`FileType::SystemFile`] nor [`FileType::UserFile`]
    /// (`pinyin.cpp:457`), an unused row included.
    #[must_use]
    pub fn phrase_library_file_type(&self, index: u8) -> Option<FileType> {
        self.runtime
            .table_conf()
            .default_row(index)
            .map(|row| row.file_type)
    }

    /// Whether the user dictionary holds `token` whole: `token` is a user token
    /// ([`crate::dictionary::is_user_token`]), its item is present and readable, the
    /// phrase-table row of its text lists it, and the user index holds an entry for each
    /// of its readings.
    ///
    /// [`Session::remove_user_candidate`](crate::editor::Session::remove_user_candidate)
    /// panics for a token that is a user token and fails one of the other three
    /// (`pinyin.cpp:3743`, `:3750`, `:3759`). The check reads the user tables as they
    /// are in memory: it says nothing of the stored-data panics of the user bigram mask
    /// that the removal also lists.
    #[must_use]
    pub fn has_complete_user_phrase(&self, token: PhraseToken) -> bool {
        crate::dictionary::is_user_token(token)
            && self.runtime.user_store().holds_complete_phrase(token)
    }

    /// Run public context fini now; retained C handles may still borrow the
    /// same runtime afterwards. Releasing the last owner does not repeat it.
    pub fn finish(&mut self) {
        self.runtime.finish();
    }

    // pinyin_init, pinyin.cpp:329-346; zhuyin_init, zhuyin.cpp:273-292. The directory
    // arguments are native paths.
    /// Opens a context the way the library's init does: the system tables plus the
    /// optional user directory, health-checked. The option word starts at the value
    /// that the library's init stores, and the schemes at the header defaults.
    ///
    /// Both directories are paths, not text: the pin keeps `g_strdup` of the
    /// caller's bytes (`pinyin.cpp:332`, `zhuyin.cpp:276`) and opens them
    /// as they are, so a directory whose name is not UTF-8 opens too.
    ///
    /// `user_dir` is the init's own argument: `None` is a NULL user dir —
    /// transient user state — while `Some("")` is a user dir, the working
    /// directory, as upstream's `g_strdup("")` is (#619). The two are
    /// different inputs. An empty system path resolves files in the working directory.
    ///
    /// Profile checks and marker writes can precede a later failure during library
    /// loading. A linked Kyoto Cabinet other than 1.2.x or Berkeley DB other than 5.3
    /// fails the open before them, with nothing written in the user directory.
    ///
    /// # Errors
    ///
    /// Returns [`OpenError`] with the typed initialization error. `events` gets each
    /// library file that did not map, as the open meets it.
    ///
    /// # Panics
    ///
    /// Panics where the pin's init asserts: a library row whose chunk header does not
    /// read (`memory_chunk.h:493`), a row that names no user file (`memory_chunk.h:434`),
    /// an addon row with an index outside the libraries (`table_info.cpp:276`), a default
    /// row of the dictionary kind (`pinyin.cpp:388`), a saved log whose merge asserts
    /// (`pinyin.cpp:276`, `zhuyin.cpp:219`), and, on Berkeley DB, a user bigram database that
    /// `db_create` does not make (`ngram_bdb.cpp:52`, `:62`).
    ///
    /// # Aborts
    ///
    /// Aborts where the pin's init calls `abort()`: a `table.conf` token that it cannot
    /// read (`table_info.cpp:119`, `:132`, `:142`, `:156`, `:175`), and a `user.conf` in
    /// the user directory whose database format it does not know (`table_info.cpp:132`).
    ///
    /// These conditions all concern stored data and the store's own operations, as the
    /// [module documentation](crate::editor#panics-and-aborts) describes.
    pub fn open(
        system_dir: &Path,
        user_dir: Option<&Path>,
        events: &mut dyn FnMut(Event<'_>),
    ) -> Result<Self, OpenError> {
        // The libraries whose file is absent load as unloaded and the open
        // goes on; the pin's lines for them follow the user profile's
        // (`check_format` runs before the library loop), on its stream, and
        // stop where the loop dies.
        let runtime = Runtime::open_with_law_reporting(
            system_dir,
            user_dir,
            F::DICTIONARY_LAW,
            &mut |path| {
                events(Event::MapFailed { path });
            },
        );
        let runtime = runtime?;
        Ok(Self {
            runtime,
            options: F::DEFAULT_OPTIONS,
            schemes: F::Schemes::default(),
        })
    }

    /// `set_options`'s law: the word is stored (074a2219
    /// `pinyin.cpp:1299-1307`). Every instance reads it when an operation
    /// binds.
    pub fn set_options(&mut self, options: OptionBits) {
        self.options = options;
    }

    // _write_files and _rename_files, pinyin.cpp:933–1130, table_info.cpp:382.
    // MemoryChunk::mmap and save, memory_chunk.h:432–439,493,541–548. SubPhraseIndex::load
    // layout refusal uses the empty sub-index without its critical
    // (docs/findings/upstream-divergences.md#phrase-library-layout-faults-write-no-critical).
    /// Saves a modified user profile (`pinyin_save`, `zhuyin_save`). A clean or transient
    /// profile has nothing to save. Ordinary write and rename failures are reported as the
    /// save proceeds. A hard stop can leave earlier file changes in place.
    ///
    /// A failed chunk-header write, a failed header read during a remap and a fatal database
    /// copy end the operation at the pin's assert. `Ok` means the save sequence completed.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError`].
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a failed chunk-header write
    /// (`memory_chunk.h:536-537`), a failed header read of a remap (`memory_chunk.h:493`)
    /// and a failed database copy (`bdb_utils.h:61`, `:67`; `tkrzwdb_utils.h:65`, `:72`).
    pub fn save_user(&mut self, events: &mut dyn FnMut(Event<'_>)) -> Result<(), SaveError> {
        let events = core::cell::RefCell::new(events);
        let store = self.runtime.user_store();
        if !store.has_user_directory() {
            return Err(SaveError::NoUserDirectory);
        }
        if !store.is_modified() {
            return Err(SaveError::NotModified);
        }
        // `pinyin_save`/`zhuyin_save` rebuild every sub-index from its
        // items before `_write_files` (`pinyin.cpp:1139`,
        // `zhuyin.cpp:554`); the failed empty sub-index's local total
        // becomes zero, while the facade aggregate already excludes it.
        let compacted = self.compact_layout_failed();
        let unloaded = self.runtime.unloaded_libraries();
        let store = self.runtime.user_store_mut();
        // `_write_files` maps each loaded system library again, in the
        // library loop, to diff it against the live one (`pinyin.cpp:955`,
        // `zhuyin.cpp:588`), after the earlier libraries' files are written.
        // A file `MemoryChunk::mmap` refuses gets its `mmap %s failed!` line
        // there (row 76), on the stream the save's rename and marker lines
        // use. A library that is a directory the pin asserts on
        // (`memory_chunk.h:493`, register row 96) stops the save there.
        let baseline = |nibble: u8,
                        originals: &crate::dictionary::user::SystemOriginals|
         -> crate::dictionary::user::SaveBaseline {
            match crate::dictionary::user::read_save_baseline(originals, unloaded, nibble) {
                Ok(baseline) => baseline,
                Err(crate::dictionary::user::SaveRemapFault::Unmappable(path)) => {
                    (events.borrow_mut())(Event::MapFailed { path: &path });
                    crate::dictionary::user::SaveBaseline::Unmappable
                }
            }
        };
        let saved = store.save_reporting_with_baseline(&compacted, baseline, &mut |from, to| {
            (events.borrow_mut())(Event::RenameFailed { from, to });
        });
        match saved {
            Ok(()) => (),
            // Row 76: the save stopped at a library whose file cannot be
            // mapped again, with the session still dirty.
            Err(UserStoreError::SaveRemapFailed) => return Err(SaveError::RemapFailed),
            // Row 112: stop before the undefined copy, preserving earlier file
            // effects and keeping the session dirty for retry.
            Err(UserStoreError::SaveTooLarge) => return Err(SaveError::TooLarge),
            Err(
                UserStoreError::Io(_)
                | UserStoreError::Store(_)
                | UserStoreError::InvalidPhrase
                | UserStoreError::Persistence
                | UserStoreError::UnigramTotalOverflow
                | UserStoreError::OverlongIndexKey
                | UserStoreError::NonTokenUserBigramKey
                | UserStoreError::ShortUserBigramValue
                | UserStoreError::PartialUserBigramTail
                | UserStoreError::ResidualUserBigramGram
                | UserStoreError::LibraryLoop(_)
                | UserStoreError::TrainingSetFreqMiss
                | UserStoreError::UserReadingRemoval
                | UserStoreError::FailedUserBigramStore,
            ) => return Err(SaveError::Store),
        };
        // Each failed rename went to `events` as it happened, before the save
        // wrote a failed marker's `write %s failed.` line, in the pin's order.
        Ok(())
    }

    /// `FacadePhraseIndex::compact` over the system layout-failed empty
    /// sub-indices. The pin calls it before a save (`pinyin.cpp:1139`,
    /// `zhuyin.cpp:554`), at `end_add_phrases` (`pinyin.cpp:657`,
    /// `zhuyin.cpp:542`) and at the end of `mask_out` (`pinyin.cpp:1294`,
    /// `zhuyin.cpp:829`). Returns the compacted nibbles.
    #[must_use]
    pub(crate) fn compact_layout_failed(&mut self) -> Vec<u8> {
        self.runtime.compact_layout_failed()
    }

    /// Runs `pinyin_mask_out` / `zhuyin_mask_out`: removes the user data whose token
    /// matches `value` under `mask`, then reloads each loaded system library with its
    /// masked log. Returns the pin's answer.
    ///
    /// # Errors
    ///
    /// Returns [`MaskOutError::PartialBigram`] for a user bigram value with a partial
    /// item tail, which the pin's mask reads past (`ngram.cpp:76-86`).
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a user bigram key that is not a token
    /// (`ngram_bdb.cpp:199`), a gram shorter than its total (`memory_chunk.h:390`), a
    /// gram that keeps a residual total (`ngram.cpp:70`), a library that is a
    /// directory (`memory_chunk.h:493`), and the asserts of a reloaded library's log
    /// (`phrase_index_logger.h:202`, `:245`, `:257`; `phrase_index.cpp:745`).
    ///
    /// # Aborts
    ///
    /// Aborts where the pin calls `abort()`: a user pinyin index key past sixteen
    /// syllables (`chewing_large_table2_bdb.cpp:529`).
    #[expect(clippy::panic_in_result_fn, reason = "the pin asserts here")]
    pub fn mask_out(
        &mut self,
        mask: u32,
        value: u32,
        events: &mut dyn FnMut(Event<'_>),
    ) -> Result<bool, MaskOutError> {
        // The user tables come first (`pinyin.cpp:1228-1230`,
        // `zhuyin.cpp:763-765`): their faults precede any system library or
        // journal, so find them before opening one. This changes no state.
        let checked = match self.runtime.user_store().check_mask_out(mask, value) {
            Ok(checked) => checked,
            Err(error) => return mask_store_fault(&error),
        };
        // Then the pin's loop (`pinyin.cpp:1260-1294`): it maps library i,
        // reads its log once and checks its headers, then goes to library
        // i+1, so the first fault in that order decides and no later library
        // is opened. A refused remap (row 76) ends the call before any
        // effect. A journal header fault (rows 91, 92) or a directory (row
        // 96) ends the walk; the replay below then meets it in the recorded
        // order, after the earlier libraries' own merges.
        let mut logs = MaskLogs::default();
        let mut stop = None;
        let store = self.runtime.user_store();
        let walk = {
            let runtime = &self.runtime;
            let mut remap = runtime.begin_system_remap();
            while let Some(step) = runtime.remap_next(&mut remap) {
                match step {
                    RemapStep::Mapped(index) => {
                        stop = store.read_mask_log(&mut logs, index, mask, value);
                        if stop.is_some() {
                            break;
                        }
                    }
                    RemapStep::Unmappable(path) => {
                        events(Event::MapFailed { path: &path });
                        return Ok(true);
                    }
                    RemapStep::Directory => {
                        stop = Some(MaskStop::Directory);
                        break;
                    }
                }
            }
            remap
        };
        let store = self.runtime.user_store_mut();
        // The user tables masked (`pinyin.cpp:1228-1230`, `zhuyin.cpp:763-765`).
        // The remap walk and the log reads above wrote nothing to them, so
        // the check at the top of the call still holds.
        if let Err(error) = store.apply_mask_out(checked, mask, value) {
            return mask_store_fault(&error);
        }
        // Then the phrase index loop: each loaded system sub-index is
        // replaced before its disk log is replayed with the mask; the loop
        // skips a sub-index `get_range` reports missing (074a2219
        // pinyin.cpp:1234-1291, zhuyin.cpp:769-826), which the runtime's
        // remap leaves out. The separate phrase table is retained.
        //
        // Each library is mapped (`pinyin.cpp:1264`, its `mmap %s failed!`
        // line written there) before its log is merged; a library that is a
        // directory the pin asserts on (`memory_chunk.h:493`, register row
        // 96) ends the loop after the libraries before it were mapped and
        // merged, and a merge of theirs that asserts comes first.
        {
            let mut originals = walk.into_originals();
            self.runtime
                .user_store_mut()
                .reload_system_libraries_prefetched(&mut originals, mask, value, logs);
            self.runtime.install_baselines(originals);
            // The replay stops at the first library whose merge asserts, so
            // a fault the walk found comes after the merges before it.
            if let Some(MaskStop::Journal(site)) = stop {
                assert!(site.is_empty(), "the pin asserts at {site}");
            }
            assert!(
                stop != Some(MaskStop::Directory),
                "the pin asserts at memory_chunk.h:493"
            );
            // The mask ends with a compact (`pinyin.cpp:1294`,
            // `zhuyin.cpp:829`); the failed empty sub-index's local
            // total becomes zero.
            let _compacted = self.compact_layout_failed();
        }
        self.runtime.user_store_mut().compact_libraries();
        Ok(true)
    }

    /// `pinyin_load_phrase_library`'s body (074a2219 `pinyin.cpp:446-459`,
    /// `_load_phrase_library` `:234-322`; `zhuyin.cpp:361-375`, `:178-266`):
    /// an in-memory transition of the session, as the pin's. A library that
    /// is loaded answers `false` (`get_range` found its sub-index,
    /// `:242-244`). An unloaded system library is mapped again, whether or not
    /// its row names a user file (`:246-264`), and only its saved `.dbin` is
    /// merged, an unreadable one being an empty log; an unloaded `USER_FILE`
    /// library comes back from its saved chunk, or empty
    /// (`:303-321`). The runtime's visibility mask then clears and the call
    /// answers `true`. A system file that cannot be mapped again is the pin's
    /// SIGSEGV: the library stays unloaded behind its mask,
    /// the call answers `true`, and the next load maps the file again.
    /// Nothing is written to disk, and nothing that can fail is: the pin has
    /// no failing site here.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an in-range row with the wrong file type
    /// (`pinyin.cpp:457`), a library header read that fails (`memory_chunk.h:493`), and
    /// a saved `.dbin` whose merge reaches an assert (`phrase_index_logger.h:202`,
    /// `:245`, `:257`; `memory_chunk.h:390`), with the library still unloaded.
    ///
    /// [`Self::phrase_library_file_type`] answers the first before the call: an index
    /// in range whose type is neither [`FileType::SystemFile`] nor
    /// [`FileType::UserFile`] panics. The others concern stored data.
    #[must_use]
    pub fn load_phrase_library(&mut self, index: u8, events: &mut dyn FnMut(Event<'_>)) -> bool {
        let runtime = &self.runtime;
        let Some(row) = runtime.table_conf().default_row(index) else {
            // Out of the sixteen sub-indices: the pin's first guard.
            return false;
        };
        assert!(
            matches!(row.file_type, FileType::SystemFile | FileType::UserFile),
            "the pin asserts at pinyin.cpp:457"
        );
        // A reload maps the file again (`pinyin.cpp:256`); a library that is
        // a directory the pin asserts on kills it there
        // (`memory_chunk.h:493`), before anything changes. A library that is
        // still loaded is not mapped again.
        if runtime.dict().library_visible(index) {
            return false;
        }
        // The sub-index `unload` freed comes back as the system chunk plus
        // the saved log, so the session's unsaved changes to the library
        // are gone (`pinyin.cpp:264-277`, `phrase_index.cpp:237-248`;
        // `zhuyin.cpp:208-221`). The user index tables keep their entries.
        // The session takes the replacement before the mask clears, so no
        // reader sees the freed state again. The system chunk mapped below
        // sits behind the mask and is mapped again by the next load.
        //
        // A `USER_FILE` library comes back from its saved chunk, or empty
        // when there is none (`pinyin.cpp:303-321`, `zhuyin.cpp:247-265`);
        // a token the dropped session had allocated dangles as in policy
        // row 102.
        //
        // The saved `.dbin`'s merge can reach a pin assertion (rows 91 and
        // 108, `pinyin.cpp:276`, `zhuyin.cpp:219`): that is returned with
        // nothing replaced and the library still unloaded.
        let user_file = matches!(row.file_type, FileType::UserFile);
        let mut walk = runtime.begin_library_reload(index);
        let step = runtime.remap_next(&mut walk);
        assert!(
            !matches!(step, Some(RemapStep::Directory)),
            "the pin asserts at memory_chunk.h:493"
        );
        match step {
            // Not reached: the assert above.
            Some(RemapStep::Directory) => std::process::abort(),
            Some(RemapStep::Unmappable(path)) => {
                events(Event::MapFailed { path: &path });
                return true;
            }
            None if !user_file => return true,
            Some(RemapStep::Mapped(_)) | None => {}
        }
        let mut originals = walk.into_originals();
        let store = self.runtime.user_store_mut();
        if user_file {
            store.load_user_library(index);
        } else if store.is_system_library(index) {
            // The merge of the saved `.dbin` asserts where the pin's does
            // (`pinyin.cpp:276`, `zhuyin.cpp:219`).
            store.load_system_libraries_retaining(&mut originals);
        }
        // A row that names no user file has no journal in the session: its new
        // mapping, published below, is all there is to replace.
        self.runtime.install_baselines(originals);
        self.runtime.load_library(index)
    }

    /// `FacadePhraseIndex::unload` behind `pinyin_unload_phrase_library`
    /// and `zhuyin_unload_phrase_library` (074a2219 `pinyin.cpp:464-475`,
    /// `zhuyin.cpp:379-390`, `phrase_index.cpp:261-268`), for an index that
    /// the flavour lets through: an in-memory transition of the session, as
    /// the pin's. The library's sub-index goes with everything the session
    /// changed in it and its share of the facade total, the runtime's
    /// visibility mask sets, and the call answers the runtime's `true`.
    /// Nothing is written to disk: a save skips the library while it is
    /// unloaded (`pinyin.cpp:928-933`), and the pin has no failing site here.
    fn unload_library(&mut self, index: u8) -> bool {
        let runtime = &self.runtime;
        // `unload` deletes the sub-index and takes its total out of the
        // facade (`phrase_index.cpp:261-268`): the session's changes to the
        // library and its saved log's share go now, not at the next load.
        // A `USER_FILE` library is dropped whole and comes back from the
        // saved chunk (`pinyin.cpp:303-321`).
        let user_file = runtime
            .table_conf()
            .default_row(index)
            .is_some_and(|row| matches!(row.file_type, FileType::UserFile))
            && runtime.dict().library_visible(index);
        let system_file = runtime.dict().library_visible(index)
            && runtime.dict().system().libraries().is_loaded(index);
        {
            let store = self.runtime.user_store_mut();
            if user_file {
                store.unload_user_library(index);
            } else if system_file {
                store.reset_system_library(index);
            }
        }
        self.runtime.unload_library(index)
    }

    /// The import iterator's close step (`pinyin_end_add_phrases`,
    /// `zhuyin_end_add_phrases`, 074a2219 `pinyin.cpp:655-660`,
    /// `zhuyin.cpp:540-545`): `FacadePhraseIndex::compact` (`:657`, `:542`)
    /// rebuilds each sub-index from its items, so a layout-failed empty
    /// sub-index's local total becomes zero, and `m_modified` arms the next
    /// save. The constructors do not compact (`pinyin.cpp:506-512`,
    /// `zhuyin.cpp:392-398`): while an iterator is open, an unload of a
    /// layout-failed library takes its local total out of the facade total
    /// (`phrase_index.cpp:261-269`).
    pub fn end_import(&mut self) {
        let _compacted = self.compact_layout_failed();
        let user = self.runtime.user_store_mut();
        user.compact_libraries();
        user.mark_modified();
    }

    /// Trains a retained composition at sentence row `index` against the current context
    /// storage (`pinyin_train`, `pinyin.cpp:2670-2690`; `zhuyin.cpp:1696-1715`). A context
    /// without a user directory, or a composition without a training plan, answers
    /// `Ok(false)`.
    ///
    /// # Errors
    ///
    /// Propagates the training error after any preceding observations have been applied.
    ///
    /// # Aborts
    ///
    /// Terminates where the pin's own training abort fires: the index past nonempty results
    /// (`pinyin.cpp:2684` at 074a2219), a stale forced token (`phonetic_lookup.h:868`) or a
    /// stale span (`storage/phonetic_key_matrix.cpp:661`, `:663`, `:664`).
    pub(crate) fn train(
        &mut self,
        instance: &Instance<F>,
        index: u8,
    ) -> Result<bool, crate::editor::TrainError> {
        self.runtime.train_session(&instance.session, index)
    }
}

#[cfg(test)]
mod tests;

impl Context<Pinyin> {
    /// Unloads default library `index`, as `pinyin_unload_phrase_library` does
    /// (`pinyin.cpp:464-475`): only GBK (library 2, `GBK_DICTIONARY`) unloads. Every other
    /// index answers `false` and changes nothing. GBK answers `true`, also when it is
    /// already unloaded: the library's sub-index goes with everything the session
    /// changed in it and its share of the facade total, as an in-memory transition. Nothing
    /// is written to disk, and the pin has no failing site
    /// ([register entry](https://github.com/shenghaoc/oxpinyin/blob/main/docs/findings/upstream-divergences.md#a-library-unload-or-reload-writes-nothing-to-the-user-store-policy-row-103)).
    ///
    /// The refusal is more than parity. A context that unloaded the libraries that the pin
    /// keeps can reach a facade total of zero ([`Self::unigram_total`]), a state the pin has
    /// no way into, and the next ranking asserts on it (`pinyin.cpp:1859`).
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an index outside the sixteen libraries
    /// (`pinyin.cpp:466`).
    #[must_use]
    pub fn unload_phrase_library(&mut self, index: u8) -> bool {
        assert!(
            index < crate::dictionary::PHRASE_LIBRARY_COUNT,
            "the pin asserts at pinyin.cpp:466"
        );
        index == GBK_DICTIONARY && self.unload_library(index)
    }

    /// Unloads the system addon library `index`, whether or not it was loaded. The pin
    /// answers `true` for every index it accepts (`pinyin.cpp:497-503`), so there is
    /// nothing to return.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an index outside the sixteen libraries
    /// (`pinyin.cpp:499`).
    pub fn unload_system_addon(&mut self, index: u8) {
        assert!(
            index < crate::dictionary::PHRASE_LIBRARY_COUNT,
            "the pin asserts at pinyin.cpp:499"
        );
        self.runtime.unload_system_addon(index);
    }

    /// `load_addon_phrase_library`'s body: the runtime's addon load, with
    /// the `mmap %s failed!` line the pin writes when the library file does
    /// not map (`pinyin.cpp:290`); the answer is the runtime's, `false` for
    /// a failure.
    ///
    /// # Errors
    ///
    /// [`AddonLoadError::NullChunk`] when the addon row names no chunk and the directory
    /// in its place cannot be opened or does not read as a chunk header.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: a failed library header read (`memory_chunk.h:493`),
    /// which includes a row that names no chunk where the directory reads as one.
    pub fn load_addon_phrase_library(
        &mut self,
        index: u8,
        events: &mut dyn FnMut(Event<'_>),
    ) -> Result<bool, AddonLoadError> {
        let runtime = &mut self.runtime;
        match runtime.load_system_addon_reporting(index) {
            Ok(loaded) => Ok(loaded),
            Err(crate::editor::runtime::LibraryError::NullChunk) => {
                // The directory does not read as the chunk of a row that names none.
                events(Event::MapFailed {
                    path: runtime.system_dir(),
                });
                Err(AddonLoadError::NullChunk)
            }
            // Not reached: only the prefetch of a mask walk defers the header read.
            Err(crate::editor::runtime::LibraryError::DeferredHeaderRead) => std::process::abort(),
            Err(
                error @ (crate::editor::runtime::LibraryError::Io(_)
                | crate::editor::runtime::LibraryError::Format(_)
                | crate::editor::runtime::LibraryError::Layout(_)
                | crate::editor::runtime::LibraryError::Unmappable { .. }),
            ) => {
                if let Some(path) = error.unmappable_path() {
                    events(Event::MapFailed { path });
                }
                Ok(false)
            }
        }
    }

    // pinyin_set_double_pinyin_scheme, pinyin.cpp:1155-1159; DoublePinyinParser2::set_scheme,
    // pinyin_parser2.cpp:578-615.
    /// Selects the double-pinyin scheme, as the pin's parser does, with its fallback
    /// spellings: the key pairs that ZRM, PYJJ and XHE give syllables without an initial
    /// (ZRM `aa` for `a`). libzhuyin has no double pinyin.
    pub fn set_double_scheme(&mut self, scheme: DoublePinyinScheme) {
        self.schemes.double = scheme;
        self.schemes.double_fallback_cleared = false;
    }

    // DoublePinyinParser2::set_scheme, pinyin_parser2.cpp:580, :614.
    /// Turns off the fallback spellings of the double-pinyin scheme and keeps the scheme:
    /// what the pin's parser does for a value that names no scheme. The next
    /// [`Self::set_double_scheme`] turns them back on.
    pub fn clear_double_fallback(&mut self) {
        self.schemes.double_fallback_cleared = true;
    }
}

impl Context<Zhuyin> {
    /// Unloads default library `index`, as `zhuyin_unload_phrase_library` does
    /// (`zhuyin.cpp:379-390`): every library but TSI (library 1, `TSI_DICTIONARY`). TSI
    /// answers `false` and changes nothing. Any other index answers `true`, also when it is
    /// already unloaded: the library's sub-index goes with everything the session
    /// changed in it and its share of the facade total, as an in-memory transition. Nothing
    /// is written to disk, and the pin has no failing site
    /// ([register entry](https://github.com/shenghaoc/oxpinyin/blob/main/docs/findings/upstream-divergences.md#a-library-unload-or-reload-writes-nothing-to-the-user-store-policy-row-103)).
    ///
    /// The refusal is more than parity. A context that unloaded the libraries that the pin
    /// keeps can reach a facade total of zero ([`Self::unigram_total`]), a state the pin has
    /// no way into, and the next ranking asserts on it (`zhuyin.cpp:1261`).
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an index outside the sixteen libraries
    /// (`zhuyin.cpp:381`).
    #[must_use]
    pub fn unload_phrase_library(&mut self, index: u8) -> bool {
        assert!(
            index < crate::dictionary::PHRASE_LIBRARY_COUNT,
            "the pin asserts at zhuyin.cpp:381"
        );
        index != TSI_DICTIONARY && self.unload_library(index)
    }
}
