//! The candidates of one instance: the rows of the last guess, with the text of every
//! row in one buffer.
//!
//! The pin keeps one `GArray` of `lookup_candidate_t` and one `g_strdup`ed string for
//! each row (`pinyin.cpp:97-108`, `:1335-1355` at 074a2219). [`Candidates`] keeps the
//! rows in one vector and the strings, each with a NUL after it, in one byte buffer.
//! A guess clears both and fills them again, so the buffers keep their capacity and a
//! guess of the same size allocates nothing.
//!
//! A row and its text stay where they are until the next call that rebuilds the list:
//! a candidate guess, a predicted guess, a reset, or the drop of the instance. These are
//! the calls at which the pin frees its array.

use core::cell::Cell;

use crate::dictionary::vocab::PhraseToken;
use crate::editor::flavor::Flavor;
use crate::input::Column;

/// What a choose reads off a candidate: the pin's `m_token`, `m_begin`, `m_end` and
/// `m_nbest_index` (074a2219 `pinyin.cpp:97-105`; `zhuyin.cpp:78-85`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CandidateKey {
    /// The phrase token of the row. A sentence row and a punctuation row have none.
    pub token: Option<PhraseToken>,
    /// The first column of the span that the row covers. The value is the pin's
    /// `guint16`: a column past 65535 wraps.
    pub begin: Column,
    /// The column after the span, with the same width.
    pub end: Column,
    /// The rank of a sentence row in the n-best results.
    pub nbest_index: u8,
}

/// What a choose writes to the chosen row. Pass it to [`Candidate::apply`].
#[derive(Debug, Eq, PartialEq)]
pub struct CandidateRewrite<F: Flavor> {
    kind: F::CandidateKind,
    token: PhraseToken,
}

// Not derived: a derive would ask `F: Copy`, and the fields are `Copy` for every flavour.
impl<F: Flavor> Clone for CandidateRewrite<F> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<F: Flavor> Copy for CandidateRewrite<F> {}

impl<F: Flavor> CandidateRewrite<F> {
    pub(crate) const fn new(kind: F::CandidateKind, token: PhraseToken) -> Self {
        Self { kind, token }
    }
}

/// The length of a row with no text. `push` refuses it: the NUL after such a text would
/// pass the 32-bit offsets.
const NO_TEXT: u32 = u32::MAX;

/// One row of the candidate list.
pub struct Candidate<F: Flavor> {
    /// The byte offset of the text in the buffer of the list.
    start: u32,
    /// The byte length of the text, without its NUL, or [`NO_TEXT`] for a row with no
    /// text.
    len: u32,
    /// The address of the text. The C interface reads the string from the row alone,
    /// with no instance (`pinyin.cpp:2873-2878`, `zhuyin.cpp:1865-1870`). The list
    /// keeps the address current when its buffer moves. The row never reads through
    /// it. With this field a row is neither `Send` nor `Sync`, and so an instance is
    /// neither: nothing shares one between threads. A plain pointer needs no check
    /// when a row is made.
    text_ptr: *const u8,
    /// The token. The libpinyin choose writes it (`pinyin.cpp:2559-2562`).
    token: Cell<Option<PhraseToken>>,
    begin: u16,
    end: u16,
    /// The kind. The libpinyin choose writes it too.
    kind: Cell<F::CandidateKind>,
    nbest_index: u8,
}

// The width of a row: a field that grows it shows up here.
#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(core::mem::size_of::<Candidate<crate::editor::Pinyin>>() == 32);
    assert!(core::mem::size_of::<Candidate<crate::editor::Zhuyin>>() == 32);
};

impl<F: Flavor> Candidate<F> {
    /// The kind of the row.
    #[must_use]
    pub fn kind(&self) -> F::CandidateKind {
        self.kind.get()
    }

    /// The values that a choose reads off the row.
    #[must_use]
    pub fn key(&self) -> CandidateKey {
        CandidateKey {
            token: self.token.get(),
            begin: Column::new(usize::from(self.begin)),
            end: Column::new(usize::from(self.end)),
            nbest_index: self.nbest_index,
        }
    }

    /// Writes the result of a choose to the row.
    pub fn apply(&self, rewrite: CandidateRewrite<F>) {
        self.kind.set(rewrite.kind);
        self.token.set(Some(rewrite.token));
    }

    /// The text of the row, when the row has text and its bytes are UTF-8.
    ///
    /// A row has no text when its phrase item could not be read and it is the only row
    /// of the list. The pin lists that row with a NULL string (`pinyin.cpp:110`,
    /// `:1627-1645`, `:1995-2039` at 074a2219).
    #[must_use]
    pub fn text(&self) -> Option<&str> {
        core::str::from_utf8(self.text_c_str()?.to_bytes()).ok()
    }
}

impl<F: Flavor> core::fmt::Debug for Candidate<F> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Candidate")
            .field("kind", &self.kind.get())
            .field("key", &self.key())
            .finish_non_exhaustive()
    }
}

/// The candidate list of one instance.
pub struct Candidates<F: Flavor> {
    rows: Vec<Candidate<F>>,
    /// The texts of the rows, each with a NUL after it.
    text: Vec<u8>,
}

impl<F: Flavor> core::fmt::Debug for Candidates<F> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(&self.rows).finish()
    }
}

impl<F: Flavor> core::ops::Deref for Candidates<F> {
    type Target = [Candidate<F>];

    fn deref(&self) -> &[Candidate<F>] {
        &self.rows
    }
}

impl<'a, F: Flavor> IntoIterator for &'a Candidates<F> {
    type Item = &'a Candidate<F>;
    type IntoIter = core::slice::Iter<'a, Candidate<F>>;

    fn into_iter(self) -> Self::IntoIter {
        self.rows.iter()
    }
}

impl<F: Flavor> Candidates<F> {
    /// An empty list. It allocates nothing.
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self {
            rows: Vec::new(),
            text: Vec::new(),
        }
    }

    /// The text of `candidate` with its NUL, as the buffer holds it.
    #[cfg(test)]
    fn terminated_text(&self, candidate: &Candidate<F>) -> &[u8] {
        let start = candidate.start as usize;
        &self.text[start..=start + candidate.len as usize]
    }

    /// Removes every row and every text. The buffers keep their capacity.
    pub(crate) fn clear(&mut self) {
        self.rows.clear();
        self.text.clear();
    }

    /// Makes room for `rows` more rows and `text_bytes` more bytes of text, NULs
    /// included.
    pub(crate) fn reserve(&mut self, rows: usize, text_bytes: usize) {
        self.rows.reserve_exact(rows);
        if text_bytes > self.text.capacity() - self.text.len() {
            self.text.reserve_exact(text_bytes);
            self.repoint();
        }
    }

    /// Adds one row with the text `bytes`. Returns false, with no row added, for bytes
    /// that contain a NUL, or when the buffer would pass the 32-bit offsets.
    pub(crate) fn push(&mut self, bytes: &[u8], kind: F::CandidateKind, key: CandidateKey) -> bool {
        if bytes.contains(&0) {
            return false;
        }
        let (Ok(start), Ok(len)) = (u32::try_from(self.text.len()), u32::try_from(bytes.len()))
        else {
            return false;
        };
        // The NUL must be inside the offsets too.
        let Some(needed) = start.checked_add(len).and_then(|end| end.checked_add(1)) else {
            return false;
        };
        let moved = needed as usize > self.text.capacity();
        self.text.extend_from_slice(bytes);
        self.text.push(0);
        if moved {
            self.repoint();
        }
        self.rows.push(Candidate {
            start,
            len,
            text_ptr: self.text.as_ptr().wrapping_add(start as usize),
            token: Cell::new(key.token),
            // The pin's `guint16` fields (`pinyin.cpp:103-104`, `zhuyin.cpp:83-84`).
            begin: key.begin.get() as u16,
            end: key.end.get() as u16,
            kind: Cell::new(kind),
            nbest_index: key.nbest_index,
        });
        true
    }

    /// Adds one row with no text: the sole row whose phrase item cannot be read. The row
    /// has the length [`NO_TEXT`], which `push` never stores, so `repoint` needs no check
    /// for it.
    pub(crate) fn push_textless(&mut self, kind: F::CandidateKind, key: CandidateKey) {
        self.rows.push(Candidate {
            start: 0,
            len: NO_TEXT,
            text_ptr: self.text.as_ptr(),
            token: Cell::new(key.token),
            // The pin's `guint16` fields (`pinyin.cpp:103-104`, `zhuyin.cpp:83-84`).
            begin: key.begin.get() as u16,
            end: key.end.get() as u16,
            kind: Cell::new(kind),
            nbest_index: key.nbest_index,
        });
    }

    /// Moves the last `count` rows to the front, in their order: the result of the
    /// pin's `g_array_prepend_val` calls (`pinyin.cpp:2468-2494`).
    pub(crate) fn move_last_to_front(&mut self, count: usize) {
        let count = count.min(self.rows.len());
        self.rows.rotate_right(count);
    }

    /// Gives every row the address of its text in the buffer as it now is.
    fn repoint(&mut self) {
        let base = self.text.as_ptr();
        for row in &mut self.rows {
            // `push` put the text of the row at `start`, inside the buffer.
            row.text_ptr = base.wrapping_add(row.start as usize);
        }
    }
}

mod c_text;

#[cfg(test)]
mod tests;
