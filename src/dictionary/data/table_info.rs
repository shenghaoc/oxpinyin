//! The system `table.conf`, read the way libpinyin's
//! `SystemTableInfo2::load` reads it (`src/storage/table_info.cpp:194-294`
//! at `074a2219`), and the library set its rows describe.
//!
//! The file is scanned with the pin's own `setlocale`, `fopen`, `fscanf`,
//! `feof` and `atoi` calls through `crate::dictionary::io::config`: five header
//! directives declare versions, λ, source and database format, then the row
//! loop reads six words at a time, across line breaks, as the scanner
//! groups them. This module keeps what the pin does with each answer.
//!
//! # What the rows mean
//!
//! A `default` row names one of the sixteen default sub-indices by its
//! enum name (`RESERVED`, `GB_DICTIONARY`/`TSI_DICTIONARY` = 1,
//! `GBK_DICTIONARY` = 2, `OPENGRAM_DICTIONARY` = 3, `MERGED_DICTIONARY` = 4,
//! `ADDON_DICTIONARY` = 5, `NETWORK_DICTIONARY` = 6, `USER_DICTIONARY` = 7);
//! an `addon` row names its sub-index by `atoi` of its word, cut to a
//! `guint8`. The three file columns are the model source table, the
//! system chunk and the user chunk (`NULL` is no name); the last column is
//! the file type that decides how the pin loads and saves the library.
//! Slots no row names stay `NOT_USED`; a later row for the same slot
//! replaces the earlier one.
//!
//! # Malformed files
//!
//! At every unknown token the pin `abort()`s on, the load calls `abort()`
//! naming its site, and a header directive that does not match is the
//! pin's ordinary `false` return ([`TableConfError::Header`]). A missing
//! `source table format:` line leaves the pin comparing an uninitialised
//! buffer (`:228-229`): [`TableConfError::UninitialisedSourceFormat`].

use crate::dictionary::vocab::PHRASE_INDEX_LIBRARY_COUNT;
use std::ffi::{CStr, OsStr, OsString};
use std::path::Path;

use crate::dictionary::io::config::SystemTableInfoReader;

use crate::dictionary::data::phrase_library::directory_reads_as_a_chunk;

/// The kind of one phrase library row of `table.conf` (`PHRASE_FILE_TYPE`,
/// `table_info.h:44-49`):
/// [`Context::phrase_library_file_type`](crate::editor::Context::phrase_library_file_type)
/// reads it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileType {
    /// An unused row (`NOT_USED`).
    NotUsed,
    /// A library in the system directory, with the changes the user directory keeps
    /// in its log (`SYSTEM_FILE`).
    SystemFile,
    /// An addon dictionary in the system directory, read as it is (`DICTIONARY`).
    Dictionary,
    /// A library that lives in the user directory alone (`USER_FILE`).
    UserFile,
}

/// One default row as the pin's init loop meets it
/// ([`TableConf::default_row_steps`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DefaultRowStep<'a> {
    /// A `DICTIONARY` row: the loop asserts (`pinyin.cpp:388`,
    /// `zhuyin.cpp:330`) before it maps anything.
    Dictionary,
    /// A `SYSTEM_FILE` row that names no system chunk: `g_build_filename`
    /// returns the directory, and `MemoryChunk::mmap` reads it
    /// (`memory_chunk.h:493`).
    NullSystemFile,
    /// A `USER_FILE` row that names no user file, where the directory reads
    /// as a chunk: `MemoryChunk::load` asserts (`memory_chunk.h:434`).
    NullUserFile,
    /// A `SYSTEM_FILE` row: map `file`, then merge the row's log. With
    /// `null_user_file` the mapping happens and the log's read then asserts.
    System {
        /// The system chunk's file name.
        file: &'a FileName,
        /// The row names no user file, where that is fatal.
        null_user_file: bool,
    },
    /// A `USER_FILE` row: read the library from the user directory.
    User,
}

/// `TABLE_PHONETIC_TYPE`: the `source table format:` value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PhoneticType {
    /// `pinyin`.
    Pinyin,
    /// `zhuyin`.
    Zhuyin,
}

/// `TABLE_DATABASE_FORMAT_TYPE`: the `database format:` value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DatabaseFormat {
    /// `BerkeleyDB`.
    BerkeleyDb,
    /// `KyotoCabinet`.
    KyotoCabinet,
    /// `Tkrzw`.
    Tkrzw,
}

impl DatabaseFormat {
    /// The token `table.conf` and `user.conf` spell it with.
    #[must_use]
    pub(crate) const fn token(self) -> &'static str {
        match self {
            Self::BerkeleyDb => "BerkeleyDB",
            Self::KyotoCabinet => "KyotoCabinet",
            Self::Tkrzw => "Tkrzw",
        }
    }

    /// The format whose token is `token`.
    #[must_use]
    pub(crate) fn from_token(token: &str) -> Option<Self> {
        [Self::BerkeleyDb, Self::KyotoCabinet, Self::Tkrzw]
            .into_iter()
            .find(|format| format.token() == token)
    }
}

/// A file name as a `table.conf` column spells it: the bytes of the `%s`
/// word, kept raw (the pin opens whatever bytes it read), and joined to a
/// directory by `crate::dictionary::io::build_path` — never as `Path::join`
/// does.
///
/// A name that starts with a separator stays beneath the directory; only an
/// empty directory leaves the name as it is. The type is not `AsRef<Path>`
/// so that no caller can join it by accident.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FileName(OsString);

impl FileName {
    /// The name made of `bytes`.
    #[must_use]
    pub(crate) fn from_bytes(bytes: &[u8]) -> Self {
        Self(crate::dictionary::io::path_from_bytes(bytes).into_os_string())
    }

    /// The name with `suffix` appended (`g_strdup_printf("%s.tmp", name)`).
    #[must_use]
    pub(crate) fn with_suffix(&self, suffix: &str) -> Self {
        let mut name = self.0.clone();
        name.push(suffix);
        Self(name)
    }

    /// The name for a message (invalid bytes replaced).
    #[must_use]
    pub(crate) fn display(&self) -> std::borrow::Cow<'_, str> {
        self.0.to_string_lossy()
    }
}

impl AsRef<OsStr> for FileName {
    fn as_ref(&self) -> &OsStr {
        &self.0
    }
}

/// One `pinyin_table_info_t` (`table_info.h:51-57`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TableRow {
    /// The model source table (`m_table_filename`); `None` is `NULL`.
    pub table: Option<FileName>,
    /// The system chunk file (`m_system_filename`).
    pub system: Option<FileName>,
    /// The user chunk or diff log (`m_user_filename`).
    pub(crate) user: Option<FileName>,
    /// How the pin loads and saves the library.
    pub file_type: FileType,
}

impl TableRow {
    /// A slot no row names (`INIT_TABLE_INFO`).
    #[must_use]
    pub(crate) const fn unused() -> Self {
        Self {
            table: None,
            system: None,
            user: None,
            file_type: FileType::NotUsed,
        }
    }

    fn named(table: &[u8], system: &[u8], user: &[u8], file_type: FileType) -> Self {
        // `to_string` (`table_info.cpp:163-167`): `NULL` is no name, any
        // other word is `g_strdup`ed.
        let name = |text: &[u8]| (text != b"NULL").then(|| FileName::from_bytes(text));
        Self {
            table: name(table),
            system: name(system),
            user: name(user),
            file_type,
        }
    }
}

/// Where the scan of a `table.conf` stops. [`TableConf::load`] ends each one as
/// the pin does, at once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Stop {
    /// The pin returns `false`, or compares a buffer that it never wrote.
    Refused(TableConfError),
    /// The pin calls `abort()` at this place: `to_table_phonetic_type`
    /// (`table_info.cpp:119`), `to_table_database_format_type` (`:132`),
    /// `to_table_target` (`:142`), `to_index_of_default_tables` (`:156`) and
    /// `to_file_type` (`:175`).
    Abort(&'static str),
    /// The pin asserts at this place: `assert(0 <= index && index <
    /// PHRASE_INDEX_LIBRARY_COUNT)` (`table_info.cpp:276`).
    Assert(&'static str),
}

impl Stop {
    /// Ends the process where the pin dies. A refusal returns.
    fn end(self) -> TableConfError {
        match self {
            Self::Refused(error) => error,
            Self::Abort(_) => std::process::abort(),
            Self::Assert(site) => {
                assert!(site.is_empty(), "the pin asserts at {site}");
                // Not reached: the assert above.
                std::process::abort()
            }
        }
    }
}

/// Why a `table.conf` was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum TableConfError {
    /// `fopen` answered NULL (`:199-202`): the pin has written `open %s
    /// failed.\n` and returns `false`, after which `pinyin_init` writes
    /// `load %s failed!` and answers NULL. A path holding a NUL, which no C
    /// caller can pass, is refused here without a call.
    #[error("table.conf cannot be opened")]
    Unopenable,
    /// One of the first three directives did not match: the pin's ordinary
    /// `false` return (`:209-224`), after which `pinyin_init` writes
    /// `load %s failed!` and answers NULL. No warning.
    #[error("table.conf header does not match")]
    Header,
    /// The `source table format:` directive did not match, so the pin
    /// compares a buffer it never wrote (`:228-229`): undefined behaviour.
    #[error("table.conf has no source table format line")]
    UninitialisedSourceFormat,
}

/// A parsed system `table.conf`.
#[derive(Clone, Debug, PartialEq)]
pub struct TableConf {
    binary_format_version: i32,
    model_data_version: i32,
    lambda: f32,
    phonetic: PhoneticType,
    database_format: DatabaseFormat,
    default: Vec<TableRow>,
    addon: Vec<TableRow>,
}

impl TableConf {
    // Stock rows come from data/table.conf.in; pinyin_init loads table.conf
    // (pinyin.cpp:335–340).
    /// Constructs the stock table rows for the selected backend and supplied weight. Runtime
    /// initialization reads the installed configuration from disk.
    #[must_use]
    pub(crate) fn stock(lambda: f32) -> Self {
        let mut conf = Self {
            binary_format_version: 7,
            model_data_version: 14,
            lambda,
            phonetic: PhoneticType::Pinyin,
            database_format: DatabaseFormat::from_token(
                crate::dictionary::store::DEFAULT_STORE_DB_FORMAT,
            )
            .unwrap_or(DatabaseFormat::BerkeleyDb),
            default: vec![TableRow::unused(); usize::from(PHRASE_INDEX_LIBRARY_COUNT)],
            addon: vec![TableRow::unused(); usize::from(PHRASE_INDEX_LIBRARY_COUNT)],
        };
        let system = |conf: &mut Self, index: usize, stem: &str| {
            if let Some(slot) = conf.default.get_mut(index) {
                *slot = TableRow::named(
                    format!("{stem}.table").as_bytes(),
                    format!("{stem}.bin").as_bytes(),
                    format!("{stem}.dbin").as_bytes(),
                    FileType::SystemFile,
                );
            }
        };
        for &(index, stem) in crate::dictionary::data::SYSTEM_LIBRARY_NAMES {
            system(&mut conf, usize::from(index), stem);
        }
        for (index, file) in [(5, "addon.bin"), (6, "network.bin"), (7, "user.bin")] {
            if let Some(slot) = conf.default.get_mut(index) {
                *slot = TableRow::named(b"NULL", b"NULL", file.as_bytes(), FileType::UserFile);
            }
        }
        for &(index, stem) in crate::dictionary::data::ADDON_LIBRARY_NAMES {
            if let Some(slot) = conf.addon.get_mut(usize::from(index)) {
                *slot = TableRow::named(
                    format!("{stem}.table").as_bytes(),
                    format!("{stem}.bin").as_bytes(),
                    b"NULL",
                    FileType::Dictionary,
                );
            }
        }
        conf
    }

    /// `SystemTableInfo2::load(filename)`: the system `table.conf` as the
    /// pin's scanner reads it, or the point at which the pin returns
    /// `false` or dies.
    ///
    /// The process's `LC_NUMERIC` is `"C"` afterwards, on every path, as
    /// the pin leaves it.
    ///
    /// # Errors
    ///
    /// [`TableConfError`] where the pin returns `false`, or reads a buffer that it
    /// never wrote.
    ///
    /// # Panics
    ///
    /// Panics where the pin asserts: an addon index outside the libraries
    /// (`table_info.cpp:276`). Where the pin calls `abort()` on an unknown token
    /// (`table_info.cpp:119`, `:132`, `:142`, `:156`, `:175`), the load calls
    /// `abort()` too.
    pub fn load(
        filename: &(impl crate::dictionary::io::FileName + ?Sized),
    ) -> Result<Self, TableConfError> {
        let input =
            SystemTableInfoReader::open(filename).map_err(|_| TableConfError::Unopenable)?;
        Self::read(input).map_err(Stop::end)
    }

    /// [`Self::load`] for the fuzz harness, which must answer on every input:
    /// `None` where the pin dies.
    #[cfg(fuzzing)]
    #[must_use]
    pub fn load_or_stop(path: &Path) -> Option<Result<Self, TableConfError>> {
        let Ok(input) = SystemTableInfoReader::open(path) else {
            return Some(Err(TableConfError::Unopenable));
        };
        match Self::read(input) {
            Ok(conf) => Some(Ok(conf)),
            Err(Stop::Refused(error)) => Some(Err(error)),
            Err(Stop::Abort(_) | Stop::Assert(_)) => None,
        }
    }

    fn read(mut input: SystemTableInfoReader) -> Result<Self, Stop> {
        // Each early return drops `input`: the pin's `fclose`, without its
        // closing `setlocale` (`:209-224`).
        let mut conf = Self::read_header(&mut input)?;
        // `:254-287`, each row's checks in the pin's order.
        while !input.eof() {
            let Some(row) = input.table_row() else {
                continue;
            };
            conf.apply_row(row)?;
        }
        input.finish();
        Ok(conf)
    }

    /// The header of `table.conf`: the two versions, the lambda and the two
    /// format directives, with every table row unused.
    fn read_header(input: &mut SystemTableInfoReader) -> Result<Self, Stop> {
        let binary_format_version = input
            .binary_format_version()
            .assigned()
            .ok_or(Stop::Refused(TableConfError::Header))?;
        let model_data_version = input
            .model_data_version()
            .assigned()
            .ok_or(Stop::Refused(TableConfError::Header))?;
        let lambda = input
            .lambda_parameter()
            .assigned()
            .ok_or(Stop::Refused(TableConfError::Header))?;
        let phonetic = match input.source_table_format().assigned().map(CStr::to_bytes) {
            None => return Err(Stop::Refused(TableConfError::UninitialisedSourceFormat)),
            Some(b"pinyin") => PhoneticType::Pinyin,
            Some(b"zhuyin") => PhoneticType::Zhuyin,
            Some(_) => return Err(Stop::Abort("table_info.cpp:119")),
        };
        let database_format = input
            .database_format()
            .assigned()
            .and_then(|token| token.to_str().ok())
            .and_then(DatabaseFormat::from_token)
            .ok_or(Stop::Abort("table_info.cpp:132"))?;

        Ok(Self {
            binary_format_version,
            model_data_version,
            lambda,
            phonetic,
            database_format,
            default: vec![TableRow::unused(); usize::from(PHRASE_INDEX_LIBRARY_COUNT)],
            addon: vec![TableRow::unused(); usize::from(PHRASE_INDEX_LIBRARY_COUNT)],
        })
    }

    /// One table row, with its checks in the pin's order (`:254-287`): the
    /// target, the index, the index bound and the file type, then the write
    /// of the row.
    fn apply_row(
        &mut self,
        [target, index, table, system, user, file_type]: [&CStr; 6],
    ) -> Result<(), Stop> {
        let is_default = match target.to_bytes() {
            b"default" => true,
            b"addon" => false,
            _ => return Err(Stop::Abort("table_info.cpp:142")),
        };
        let index = if is_default {
            default_index(index.to_bytes()).ok_or(Stop::Abort("table_info.cpp:156"))?
        } else {
            // `to_index_of_addon_tables` returns `atoi` as a `guint8`.
            usize::from(crate::dictionary::io::config::atoi(index) as u8)
        };
        if index >= usize::from(PHRASE_INDEX_LIBRARY_COUNT) {
            return Err(Stop::Assert("table_info.cpp:276"));
        }
        let file_type = match file_type.to_bytes() {
            b"NOT_USED" => FileType::NotUsed,
            b"SYSTEM_FILE" => FileType::SystemFile,
            b"DICTIONARY" => FileType::Dictionary,
            b"USER_FILE" => FileType::UserFile,
            _ => return Err(Stop::Abort("table_info.cpp:175")),
        };
        let slot = if is_default {
            self.default.get_mut(index)
        } else {
            self.addon.get_mut(index)
        };
        if let Some(slot) = slot {
            *slot = TableRow::named(
                table.to_bytes(),
                system.to_bytes(),
                user.to_bytes(),
                file_type,
            );
        }
        Ok(())
    }

    /// `SystemTableInfo2::load` of `table.conf` in `system_dir`, named as
    /// `g_build_filename(system_dir, "table.conf", NULL)` names it
    /// (`pinyin.cpp:335-337`, `zhuyin.cpp:279-281`).
    ///
    /// # Errors
    ///
    /// As [`Self::load`]; a path holding a NUL is
    /// [`TableConfError::Unopenable`].
    pub fn load_from_dir(system_dir: &Path) -> Result<Self, TableConfError> {
        let path = crate::dictionary::io::build_path(system_dir, OsStr::new("table.conf"));
        if crate::dictionary::io::path_to_bytes(&path).contains(&0) {
            return Err(TableConfError::Unopenable);
        }
        Self::load(path.as_path())
    }

    /// `binary format version:`.
    #[must_use]
    pub(crate) const fn binary_format_version(&self) -> i32 {
        self.binary_format_version
    }

    /// `model data version:`.
    #[must_use]
    pub(crate) const fn model_data_version(&self) -> i32 {
        self.model_data_version
    }

    /// `lambda parameter:` as the pin holds it, a `gfloat`.
    #[must_use]
    pub const fn lambda_f32(&self) -> f32 {
        self.lambda
    }

    /// `source table format:`.
    #[must_use]
    pub const fn phonetic_type(&self) -> PhoneticType {
        self.phonetic
    }

    /// `database format:`.
    #[must_use]
    pub(crate) const fn database_format(&self) -> DatabaseFormat {
        self.database_format
    }

    /// Returns the default row at `index`, including an unused row for an unnamed slot. An
    /// index outside the library range yields [`None`].
    #[must_use]
    pub fn default_row(&self, index: u8) -> Option<&TableRow> {
        self.default.get(usize::from(index))
    }

    /// Returns the addon row at `index`, including an unused row for an unnamed slot. An
    /// index outside the library range yields [`None`].
    #[must_use]
    pub fn addon_row(&self, index: u8) -> Option<&TableRow> {
        self.addon.get(usize::from(index))
    }

    /// `SYSTEM_FILE` default rows, by sub-index: the libraries `pinyin_init`
    /// maps from the system dir.
    pub fn system_libraries(&self) -> impl Iterator<Item = (u8, &TableRow)> {
        self.rows_of(FileType::SystemFile)
    }

    /// `USER_FILE` default rows, by sub-index: the libraries that live in
    /// the user dir alone.
    pub(crate) fn user_libraries(&self) -> impl Iterator<Item = (u8, &TableRow)> {
        self.rows_of(FileType::UserFile)
    }

    /// What the init loop does at each default row, in index order
    /// (`pinyin.cpp:377-392`, `zhuyin.cpp:318-334`); a `NOT_USED` row does
    /// nothing and is left out. The pin reaches a row only after every row
    /// before it, so a caller walks these in order and stops at the first
    /// fault.
    ///
    /// `user_dir` decides whether a row without a user file is fatal: the
    /// pin reads the directory itself there (`memory_chunk.h:424-434`), which
    /// asserts only where the directory reads as a chunk.
    #[must_use]
    pub(crate) fn default_row_steps(
        &self,
        user_dir: Option<&Path>,
    ) -> Vec<(u8, DefaultRowStep<'_>)> {
        self.default_row_steps_with(user_dir.is_some_and(directory_reads_as_a_chunk))
    }

    fn default_row_steps_with(&self, has_user_dir: bool) -> Vec<(u8, DefaultRowStep<'_>)> {
        (0_u8..)
            .zip(&self.default)
            .filter_map(|(index, row)| {
                let null_user_file = row.user.is_none() && has_user_dir;
                let step = match row.file_type {
                    FileType::NotUsed => return None,
                    FileType::Dictionary => DefaultRowStep::Dictionary,
                    FileType::SystemFile => {
                        row.system
                            .as_ref()
                            .map_or(DefaultRowStep::NullSystemFile, |file| {
                                DefaultRowStep::System {
                                    file,
                                    null_user_file,
                                }
                            })
                    }
                    FileType::UserFile if null_user_file => DefaultRowStep::NullUserFile,
                    FileType::UserFile => DefaultRowStep::User,
                };
                Some((index, step))
            })
            .collect()
    }

    fn rows_of(&self, file_type: FileType) -> impl Iterator<Item = (u8, &TableRow)> {
        (0_u8..)
            .zip(&self.default)
            .filter(move |(_, row)| row.file_type == file_type)
    }

    /// The default rows by sub-index, whatever their type, in the order
    /// `_clean_user_files` walks them (`pinyin.cpp:152-167`,
    /// `zhuyin.cpp:106-121`).
    pub(crate) fn default_rows(&self) -> impl Iterator<Item = (u8, &TableRow)> {
        (0_u8..).zip(&self.default)
    }

    /// The addon libraries by sub-index: every `addon` row, whatever its
    /// type (the load call judges the type).
    pub(crate) fn addon_rows(&self) -> impl Iterator<Item = (u8, &TableRow)> {
        (0_u8..)
            .zip(&self.addon)
            .filter(|(_, row)| row.file_type != FileType::NotUsed)
    }
}

/// `to_index_of_default_tables` (`:145-157`): `TSI_DICTIONARY` and
/// `GB_DICTIONARY` are the same index (`novel_types.h:154-155`).
fn default_index(name: &[u8]) -> Option<usize> {
    Some(match name {
        b"RESERVED" => 0,
        b"GB_DICTIONARY" | b"TSI_DICTIONARY" => 1,
        b"GBK_DICTIONARY" => 2,
        b"OPENGRAM_DICTIONARY" => 3,
        b"MERGED_DICTIONARY" => 4,
        b"ADDON_DICTIONARY" => 5,
        b"NETWORK_DICTIONARY" => 6,
        b"USER_DICTIONARY" => 7,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
