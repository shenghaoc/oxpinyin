//! The C string of a candidate row: the one `unsafe` body of `editor`.
//!
//! A row keeps the address of its text, so the C interface reads the string from the
//! row alone, as the pin reads `m_phrase_string` of a `lookup_candidate_t`
//! (`pinyin.cpp:97-108` at 074a2219). A safe form needs the row to own or share its
//! text: one allocation, or one reference count, for each row of each guess.

use super::Candidate;
use crate::editor::flavor::Flavor;

impl<F: Flavor> Candidate<F> {
    /// The text of the row as a C string, or `None` for a row with no text, which the C
    /// interface gives as NULL. The string is in the buffer of the list that holds the
    /// row, so the borrow of the row keeps it valid: a list is rebuilt or dropped only
    /// through a mutable borrow.
    #[must_use]
    #[expect(
        unsafe_code,
        reason = "the row alone gives the string: the C interface reads it with no instance"
    )]
    pub fn text_c_str(&self) -> Option<&core::ffi::CStr> {
        if self.len == super::NO_TEXT {
            return None;
        }
        // SAFETY: A row exists only inside its `Candidates`, which is the only code that
        // makes one. A row with a length other than `NO_TEXT` came from `push`, which
        // wrote the `len` bytes of the text at this address with a NUL after them and no
        // NUL inside, and `repoint` gives the row the new address whenever the buffer
        // moves. The list changes only through `&mut Candidates`, which cannot exist while
        // this borrow of one of its rows lives, so the bytes stay valid and unchanged for
        // the returned lifetime.
        let terminated =
            unsafe { core::slice::from_raw_parts(self.text_ptr, self.len as usize + 1) };
        // SAFETY: `push` refuses text that holds a NUL and writes one NUL after it, so
        // these `len + 1` bytes end with their only NUL.
        Some(unsafe { core::ffi::CStr::from_bytes_with_nul_unchecked(terminated) })
    }
}
