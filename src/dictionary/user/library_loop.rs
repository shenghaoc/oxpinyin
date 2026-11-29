//! `pinyin_init`'s library loop (`pinyin.cpp:377-392`, `zhuyin.cpp:318-334`):
//! each default row is judged, then mapped, then its log merged or its user
//! file read, before the next row is looked at. The first fault ends the
//! loop, so nothing past that row is opened, mapped, read or reported.

use std::path::Path;

use crate::dictionary::data::phrase_library::LibraryError;
use crate::dictionary::data::{DefaultRowStep, TableConf};

use crate::dictionary::user::{SessionProfile, SystemOriginals};

/// The default rows of one init, and the directory their chunks live in.
#[derive(Debug)]
pub struct LibraryLoopRows<'a> {
    system_dir: &'a Path,
    steps: Vec<(u8, DefaultRowStep<'a>)>,
}

impl<'a> LibraryLoopRows<'a> {
    /// `conf`'s default rows for an init over `system_dir` and `user_dir`.
    #[must_use]
    pub fn new(system_dir: &'a Path, conf: &'a TableConf, user_dir: Option<&Path>) -> Self {
        Self {
            system_dir,
            steps: conf.default_row_steps(user_dir),
        }
    }

    /// Rows a test states step by step.
    #[cfg(test)]
    pub(crate) const fn from_steps(
        system_dir: &'a Path,
        steps: Vec<(u8, DefaultRowStep<'a>)>,
    ) -> Self {
        Self { system_dir, steps }
    }

    pub(crate) const fn system_dir(&self) -> &'a Path {
        self.system_dir
    }

    pub(crate) fn steps(&self) -> &[(u8, DefaultRowStep<'a>)] {
        &self.steps
    }

    /// The loop for an init without a user profile: the rows are judged and
    /// the libraries mapped into `originals`.
    ///
    /// # Errors
    ///
    /// The loop's first fault.
    ///
    /// # Panics
    ///
    /// Panics where [`run`] does.
    pub(crate) fn map_libraries(
        &self,
        originals: &mut SystemOriginals,
        unmapped: &mut dyn FnMut(&Path),
    ) -> Result<(), LibraryError> {
        run(&self.steps, self.system_dir, originals, None, unmapped)
    }
}

/// Walks `rows` in order and stops at the first fault.
///
/// # Errors
///
/// The row's system chunk: unmappable (`pinyin.cpp:256`, then the empty chunk), a
/// layout read past it, or [`LibraryError::NullChunk`] for a row that names no chunk
/// where the directory does not read as one.
///
/// # Panics
///
/// Panics where the pin asserts: a `DICTIONARY` row (`pinyin.cpp:388`), a row that
/// names no system chunk where the directory reads as one (`memory_chunk.h:493`), a
/// row that names no user file where the directory reads as a chunk
/// (`memory_chunk.h:434`), and the sites of the row's log.
// Out of line: init only; inlined, the loop expands to about 1,200 bytes at
// each call site.
#[inline(never)]
#[expect(clippy::panic_in_result_fn, reason = "the pin asserts here")]
pub(crate) fn run(
    rows: &[(u8, DefaultRowStep<'_>)],
    system_dir: &Path,
    originals: &mut SystemOriginals,
    mut session: Option<SessionProfile<'_>>,
    unmapped: &mut dyn FnMut(&Path),
) -> Result<(), LibraryError> {
    for &(index, step) in rows {
        assert!(
            step != DefaultRowStep::Dictionary,
            "the pin asserts at pinyin.cpp:388"
        );
        assert!(
            step != DefaultRowStep::NullUserFile,
            "the pin asserts at memory_chunk.h:434"
        );
        match step {
            // Not reached: the asserts above.
            DefaultRowStep::Dictionary | DefaultRowStep::NullUserFile => std::process::abort(),
            DefaultRowStep::NullSystemFile => {
                assert!(
                    crate::dictionary::data::phrase_library::null_chunk_writes_mmap_line(
                        system_dir
                    ),
                    "the pin asserts at memory_chunk.h:493"
                );
                unmapped(system_dir);
                return Err(LibraryError::NullChunk);
            }
            DefaultRowStep::System {
                file,
                null_user_file,
            } => {
                originals.map_library(index, system_dir, file, unmapped)?;
                if let Some(session) = &mut session
                    && let Some(live) = originals.take_live_library(index)
                {
                    session.profile.replayed.insert(index, live);
                }
                // The chunk maps first; the log's read of the directory is
                // what dies (`pinyin.cpp:268-271`, `memory_chunk.h:434`).
                assert!(!null_user_file, "the pin asserts at memory_chunk.h:434");
                if let Some(session) = &mut session {
                    session.merge_log(originals, index);
                }
            }
            DefaultRowStep::User => {
                if let Some(session) = &mut session {
                    session.read_user_library(originals, index);
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
