//! The record copy of the pin's `load_db` and `save_db` on tkrzw and
//! Berkeley DB: `copy_tkrzwdb` (`tkrzwdb_utils.h:48-74`) and `copy_bdb`
//! (`bdb_utils.h:43-74`) at 074a2219.
//!
//! Both copies `assert` on a failed destination write (`tkrzwdb_utils.h:65`,
//! `bdb_utils.h:61`) and on a source walk that ends in anything but its
//! normal end (`tkrzwdb_utils.h:72`, `bdb_utils.h:67`). The reference build
//! keeps its asserts, so the pin stops there, before the caller renames a
//! staged file or keeps a partly filled container. [`copy`] aborts at the
//! failed record operation. The soft failures before the
//! copy (a file that does not open, a missing iterator or cursor, a failed
//! unlink) stay with the callers. Kyoto Cabinet's `load_snapshot` and
//! `dump_snapshot` assert nothing and do not come here.

use crate::dictionary::store::StoreError;

/// Copies the records that `walk` hands its visitor into `set`, in the walk's
/// order. A failed `set` stops the copy at that record.
///
/// # Aborts
/// A failed destination write or source walk aborts at the pin's assertion.
pub(crate) fn copy(
    walk: impl FnOnce(&mut crate::dictionary::store::RecordSink<'_>) -> Result<(), StoreError>,
    mut set: impl FnMut(&[u8], &[u8]) -> Result<(), StoreError>,
) {
    let walked = walk(&mut |key, value| {
        #[cfg(test)]
        assert!(
            faults::source_read().is_ok(),
            "the pin asserts at bdb_utils.h:67, tkrzwdb_utils.h:72"
        );
        #[cfg(test)]
        let written = faults::destination_write().and_then(|()| set(key, value));
        #[cfg(not(test))]
        let written = set(key, value);
        assert!(
            written.is_ok(),
            "the pin asserts at bdb_utils.h:61, tkrzwdb_utils.h:65"
        );
        Ok(())
    });
    assert!(
        walked.is_ok(),
        "the pin asserts at bdb_utils.h:67, tkrzwdb_utils.h:72"
    );
}

/// Fault injection for the tests that reach copy through the store.
#[cfg(test)]
pub(super) mod faults {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::dictionary::store::StoreError;

    /// The source reads left before each later read fails; `usize::MAX`
    /// never fails.
    static SOURCE_READS: AtomicUsize = AtomicUsize::new(usize::MAX);
    /// The destination writes left before each later write fails.
    static DESTINATION_WRITES: AtomicUsize = AtomicUsize::new(usize::MAX);
    /// The iterator creations left before each later one fails.
    static ITERATORS: AtomicUsize = AtomicUsize::new(usize::MAX);

    /// Lets the next `reads` source records of every later copy in this
    /// process through, then fails each source read after them, as a native
    /// walk that reports an error does.
    pub(crate) fn fail_source_read_after(reads: usize) {
        SOURCE_READS.store(reads, Ordering::SeqCst);
    }

    /// Lets the next `writes` destination writes of every later copy in
    /// this process through, then fails each write after them, as a native
    /// `Set` or `put` that reports an error does.
    pub(crate) fn fail_destination_write_after(writes: usize) {
        DESTINATION_WRITES.store(writes, Ordering::SeqCst);
    }

    /// Lets the next `iterators` source iterators of the copies in this
    /// process be made, then fails each later one, as a `MakeIterator` or
    /// `DB->cursor` that gives no iterator does. The copy has not begun, so
    /// this failure is soft.
    pub(crate) fn fail_iterator_creation_after(iterators: usize) {
        ITERATORS.store(iterators, Ordering::SeqCst);
    }

    fn take(left: &AtomicUsize) -> Result<(), StoreError> {
        match left.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| match n {
            0 => None,
            usize::MAX => Some(usize::MAX),
            n => Some(n - 1),
        }) {
            Ok(_) => Ok(()),
            Err(_) => Err(StoreError::Io(std::io::Error::other("injected copy fault"))),
        }
    }

    pub(super) fn source_read() -> Result<(), StoreError> {
        take(&SOURCE_READS)
    }

    pub(super) fn destination_write() -> Result<(), StoreError> {
        take(&DESTINATION_WRITES)
    }

    /// The fault point before a copy's source iterator is made.
    pub(crate) fn make_iterator() -> Result<(), StoreError> {
        take(&ITERATORS)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, Write as _};

    use super::*;

    // 074a2219 bdb_utils.h:67 and tkrzwdb_utils.h:72 assert after the last successful copy.
    #[test]
    fn source_walk_failure_aborts() {
        let stderr = crate::dictionary::store::tests::death_test::assert_aborts(
            "dictionary::store::copy::tests::source_walk_failure_aborts",
            || {
                copy(
                    |sink| {
                        sink(b"one", b"1")?;
                        writeln!(io::stderr(), "read two failed").unwrap();
                        Err(StoreError::Io(io::Error::other("source walk failed")))
                    },
                    |key, value| {
                        assert_eq!((key, value), (b"one".as_slice(), b"1".as_slice()));
                        writeln!(io::stderr(), "wrote one").unwrap();
                        Ok(())
                    },
                );
            },
        );
        assert_eq!(
            stderr,
            b"wrote one\nread two failed\nthe pin asserts at bdb_utils.h:67, tkrzwdb_utils.h:72\n"
        );
    }

    // 074a2219 bdb_utils.h:61 and tkrzwdb_utils.h:65 assert at the failed write.
    #[test]
    fn destination_write_failure_aborts() {
        let stderr = crate::dictionary::store::tests::death_test::assert_aborts(
            "dictionary::store::copy::tests::destination_write_failure_aborts",
            || {
                copy(
                    |sink| {
                        sink(b"one", b"1")?;
                        sink(b"two", b"2")
                    },
                    |key, value| match (key, value) {
                        (b"one", b"1") => {
                            writeln!(io::stderr(), "wrote one").unwrap();
                            Ok(())
                        }
                        (b"two", b"2") => {
                            writeln!(io::stderr(), "write two failed").unwrap();
                            Err(StoreError::Io(io::Error::other("destination write failed")))
                        }
                        _ => panic!("unexpected record: {key:?}, {value:?}"),
                    },
                );
            },
        );
        assert_eq!(
            stderr,
            b"wrote one\nwrite two failed\nthe pin asserts at bdb_utils.h:61, tkrzwdb_utils.h:65\n"
        );
    }
}
