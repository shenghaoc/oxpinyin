//! Output allocation and diagnostics for the exposed C boundary.
//! This crate has its own copy of the glue's input conversions and of the lines that
//! the pin's glue writes to stderr. `PhraseText` has the GLib text encodings.

use std::ffi::{CStr, CString};
use std::mem::MaybeUninit;
use std::os::raw::{c_char, c_int, c_void};
use std::ptr;

use oxpinyin::input::KeyText;

// `void *malloc(size_t)` and `void free(void *)` from the host's libc. The
// C consumer links GLib, which itself links libc, so these symbols are already
// resolvable at runtime without adding a dependency.
unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
}

// Callers uphold the typed borrow's handle and serialization contracts.
macro_rules! borrow_or_return {
    ($pointer:expr, $borrow:path, $failure:expr $(, $required:ident)* $(,)?) => {{
        let pointer = $pointer;
        if pointer.is_null() $(|| $required.is_null())* {
            return $failure;
        }
        let borrow = $borrow;
        // SAFETY: The guard excludes NULL. The caller supplies the live handle
        // and the access required by this typed borrow.
        unsafe { borrow(pointer) }
    }};
}
pub(crate) use borrow_or_return;

/// Borrows the concrete backing of a C pointer.
///
/// # Safety
///
/// The caller guarantees validity and alignment through the borrow and
/// excludes overlapping mutation.
pub(crate) unsafe fn backing_ref<'a, T>(pointer: *const T) -> &'a T {
    // SAFETY: The caller supplies a valid, aligned pointer and shared access.
    unsafe { &*pointer }
}

/// Borrows the concrete backing of a C pointer exclusively.
///
/// # Safety
///
/// The caller guarantees validity and alignment through the borrow and
/// excludes all overlapping access.
pub(crate) unsafe fn backing_mut<'a, T>(pointer: *mut T) -> &'a mut T {
    // SAFETY: The caller supplies a valid, aligned pointer and exclusive access.
    unsafe { &mut *pointer }
}

// The value is evaluated only when the caller supplied an output slot.
macro_rules! write_if_nonnull {
    ($output:expr, $value:expr $(,)?) => {{
        let output = $output;
        if !output.is_null() {
            let value = $value;
            // SAFETY: The output is non-null, and the caller guarantees that
            // it is aligned and writable for its pointee type.
            unsafe { *output = value };
        }
    }};
}
pub(crate) use write_if_nonnull;

/// Converts one caller-owned returned string into a Rust string and frees
/// it with `g_free`, which releases both the GLib allocations and the
/// encoder's `malloc` buffers. Test-only; the tests read ABI-allocated
/// buffers through it.
///
/// # Safety
///
/// `ptr` is NULL or a NUL-terminated string that the library returned to the caller, who owns it.
/// The call frees it with `g_free`, so the caller does not use it again.
#[cfg(test)]
pub(crate) unsafe fn take_owned_cstr(ptr: *mut c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let text = unsafe {
        // SAFETY: The callers pass NUL-terminated buffers this library
        // returned.
        CStr::from_ptr(ptr)
    }
    .to_string_lossy()
    .into_owned();
    // SAFETY: `ptr` is a returned string the caller owns; `g_free` is its
    // deallocator.
    unsafe { glib_sys::g_free(ptr.cast()) };
    text
}

/// Borrow a nullable C string for one C call.
///
/// # Safety
///
/// Under the crate-level Strings rule, NULL is accepted. A non-NULL
/// pointer must address a live NUL-terminated string, readable through
/// its terminator in one allocation within `isize::MAX` bytes. It must
/// stay valid and unchanged for all of `'a`. The borrow must not
/// outlive the C call.
pub(crate) unsafe fn borrow_c_string<'a>(pointer: *const c_char) -> Option<&'a CStr> {
    if pointer.is_null() {
        None
    } else {
        // SAFETY: The Strings contract guarantees readable, unchanged
        // NUL-terminated storage for the returned borrow's lifetime.
        Some(unsafe { CStr::from_ptr(pointer) })
    }
}

/// `text` with a terminating NUL, the C string a GLib call reads. C reads
/// it up to its first NUL, as it reads the pin's argument.
fn c_arg(text: &[u8]) -> Vec<u8> {
    let mut arg = Vec::with_capacity(text.len() + 1);
    arg.extend_from_slice(text);
    arg.push(0);
    arg
}

/// `g_strdup(text)`: the pin's duplication of a returned string. GLib
/// allocates with `g_malloc`, so a failed allocation aborts as the pin's
/// does. The caller owns the result and frees it with `g_free`.
pub(crate) fn strdup(text: &str) -> *mut c_char {
    let arg = c_arg(text.as_bytes());
    // SAFETY: `arg` is NUL-terminated and outlives the call.
    unsafe { glib_sys::g_strdup(arg.as_ptr().cast()) }
}

/// `g_strdup(text)` for a C string that may be NULL: GLib answers NULL for
/// NULL, the pin's `g_strdup` of a failed `g_ucs4_to_utf8` result
/// (`lookup.cpp:63`, `pinyin.cpp:904`).
///
/// # Safety
///
/// `text` is NULL or a NUL-terminated string.
pub(crate) unsafe fn strdup_raw(text: *const c_char) -> *mut c_char {
    // SAFETY: The caller guarantees `text` is NULL or NUL-terminated;
    // `g_strdup` accepts NULL.
    unsafe { glib_sys::g_strdup(text) }
}

/// A key rendering made with the call `_ChewingKey::get_*_string` makes
/// (`chewing_key.cpp:47-121`): `g_strdup` of the spelling, or
/// `g_strdup_printf` with the pin's format and arguments. GLib formats and
/// allocates, so a failed allocation fails as the pin's does.
pub(crate) fn key_text(text: KeyText) -> *mut c_char {
    match text {
        KeyText::Plain(base) => strdup(base),
        KeyText::Digit(base, tone) => {
            let base = c_arg(base.as_bytes());
            // SAFETY: `%s%d` consumes one NUL-terminated `const char *`,
            // which outlives the call, and one `int`.
            unsafe {
                glib_sys::g_strdup_printf(
                    c"%s%d".as_ptr(),
                    base.as_ptr().cast::<c_char>(),
                    c_int::from(tone),
                )
            }
        }
        KeyText::Mark(base, mark) => {
            let (base, mark) = (c_arg(base.as_bytes()), c_arg(mark.as_bytes()));
            // SAFETY: `%s%s` consumes two NUL-terminated `const char *`
            // arguments, both of which outlive the call.
            unsafe {
                glib_sys::g_strdup_printf(
                    c"%s%s".as_ptr(),
                    base.as_ptr().cast::<c_char>(),
                    mark.as_ptr().cast::<c_char>(),
                )
            }
        }
    }
}

/// The keyboard symbol vector as the pin's `in_chewing_scheme` builds it
/// (`zhuyin_parser2.cpp:301-332`, `:496-544`, `:798-851`): a
/// `g_ptr_array_new`, one `g_strdup` and `g_ptr_array_add` per symbol, then
/// the terminating NULL and `g_ptr_array_free(array, FALSE)`, whose
/// segment the caller frees with `g_strfreev`. No symbol answers NULL after
/// `g_ptr_array_free(array, TRUE)`, as the pin's `false` does.
pub(crate) fn symbol_vector(items: &[impl AsRef<str>]) -> *mut *mut c_char {
    // SAFETY: `g_ptr_array_new` takes no arguments and aborts rather than
    // answering NULL.
    let array = unsafe { glib_sys::g_ptr_array_new() };
    for item in items {
        let symbol = strdup(item.as_ref());
        // SAFETY: `array` is the live array made above; it takes ownership
        // of the GLib-allocated `symbol`.
        unsafe { glib_sys::g_ptr_array_add(array, symbol.cast()) };
    }
    if items.is_empty() {
        // SAFETY: `array` is live and holds no elements; freeing the segment
        // frees nothing else.
        unsafe { glib_sys::g_ptr_array_free(array, glib_sys::GTRUE) };
        return ptr::null_mut();
    }
    // SAFETY: The array is live and GLib accepts NULL as the terminating element.
    unsafe { glib_sys::g_ptr_array_add(array, ptr::null_mut()) };
    // SAFETY: The array is live and owned here. FALSE releases only the
    // array wrapper and transfers the NULL-terminated segment to the caller.
    unsafe { glib_sys::g_ptr_array_free(array, glib_sys::GFALSE) }.cast()
}

/// The pin's `convert_to_utf8` over the sentence row's phrases
/// (`lookup/lookup.cpp:27-69`), call for call. Each phrase is converted by
/// this facade's fallible encoder, which stands for `g_ucs4_to_utf8`
/// (`:58`) and answers NULL when its allocation fails. While the result is
/// still NULL it becomes `g_strdup(phrase)` (`:62-63`), which is NULL again
/// for a NULL phrase; otherwise `g_strconcat(result, "", phrase, NULL)`
/// (`:65`, the NULL delimiter made `""` at `:33-34`), which stops at a NULL
/// phrase and so copies the result unchanged. The phrase and the previous
/// result are then freed (`:66-67`). GLib aborts if its own allocation
/// fails. NULL when every conversion failed.
pub(crate) fn sentence_text(
    phrases: impl IntoIterator<Item = impl core::borrow::Borrow<oxpinyin::editor::SentencePhrase>>,
) -> *mut c_char {
    let mut result: *mut c_char = ptr::null_mut();
    for phrase in phrases {
        let phrase = phrase.borrow();
        // A phrase whose words GLib does not convert is NULL here. The
        // bytes go straight from the phrase's words into the string of
        // their exact length.
        let converted = phrase.text_len().map_or(ptr::null_mut(), |len| {
            malloc_cstr_chunks(len, |emit| phrase.for_each_text_bytes(emit))
        });
        let previous = result;
        result = if previous.is_null() {
            // SAFETY: `converted` is NULL or this call's NUL-terminated
            // buffer; `g_strdup` answers NULL for NULL.
            unsafe { strdup_raw(converted) }
        } else {
            // SAFETY: `previous` is the NUL-terminated GLib string this loop
            // made, `""` is a static C string, `converted` is NULL (which
            // ends the list) or this call's NUL-terminated buffer, and the
            // list ends with NULL.
            unsafe {
                glib_sys::g_strconcat(
                    previous.cast_const(),
                    c"".as_ptr(),
                    converted.cast_const(),
                    ptr::null::<c_char>(),
                )
            }
        };
        // SAFETY: `converted` is NULL or this call's owned encoder buffer,
        // which the new result no longer borrows.
        unsafe { glib_sys::g_free(converted.cast()) };
        // SAFETY: `previous` is NULL or the GLib string this loop owns.
        // The new result does not borrow it.
        unsafe { glib_sys::g_free(previous.cast()) };
    }
    result
}

/// Hands C one `malloc`-allocated, NUL-terminated string of `len` bytes
/// that `fill` writes into the buffer it is given, returning how many it
/// wrote: the encoder that stands for the pin's `g_ucs4_to_utf8`
/// conversions (`pinyin.cpp:716`, `:822`, `:828`, `:1644`, `lookup.cpp:54`,
/// `:58`). Like that function it answers NULL when its allocation fails,
/// with no warning and no abort; it also answers NULL when `fill` wrote
/// another length. `fill` writes each of the `len` bytes into the
/// uninitialized buffer, none of them NUL: every caller writes phrase text,
/// whose bytes hold no NUL (`PhraseText::text_bytes`,
/// `write_stored_words_bytes`). The buffer is neither zeroed nor scanned.
/// The caller frees the result with `g_free`.
pub(crate) fn malloc_cstr_with(
    len: usize,
    fill: impl FnOnce(&mut [MaybeUninit<u8>]) -> usize,
) -> *mut c_char {
    let Some(size) = len.checked_add(1) else {
        return ptr::null_mut();
    };
    // SAFETY: `malloc` returns `size` writable bytes or null.
    let dst = unsafe { malloc(size) }.cast::<MaybeUninit<u8>>();
    if dst.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `dst` points to `size` writable bytes that this function alone
    // owns until it returns; a `MaybeUninit` slice may cover uninitialized
    // memory, so the exclusive slice is valid for its scope.
    let buffer = unsafe { std::slice::from_raw_parts_mut(dst, size) };
    if fill(&mut buffer[..len]) != len {
        // SAFETY: `dst` came from `malloc` above and was handed out nowhere.
        unsafe { free(dst.cast()) };
        return ptr::null_mut();
    }
    buffer[len].write(0);
    dst.cast::<c_char>()
}

/// [`malloc_cstr_with`] over a writer that emits its `len` bytes in
/// chunks: each chunk is copied in order after the last, and a chunk that
/// would pass `len` is dropped, so a writer that emits another total
/// answers NULL.
pub(crate) fn malloc_cstr_chunks(
    len: usize,
    emit: impl FnOnce(&mut dyn FnMut(&[u8])),
) -> *mut c_char {
    malloc_cstr_with(len, |out| {
        let mut at = 0;
        emit(&mut |bytes: &[u8]| {
            if let Some(slots) = out.get_mut(at..at + bytes.len()) {
                slots.write_copy_of_slice(bytes);
                at += bytes.len();
            }
        });
        at
    })
}

/// [`malloc_cstr_with`] over a copy of `bytes`, phrase text that holds no
/// NUL.
pub(crate) fn malloc_cstr(bytes: &[u8]) -> *mut c_char {
    malloc_cstr_with(bytes.len(), |out| {
        out.write_copy_of_slice(bytes);
        bytes.len()
    })
}

/// Logs `message` through `GLib` at warning level under the facade's
/// domain. The library's only diagnostic channel: the C ABI's frozen
/// return shapes (`false` / NULL) carry no reason, and glib is already
/// linked for the ABI's `GArray`s. A message with an interior NUL is
/// dropped rather than truncated.
pub(crate) fn log_warning(message: &str) {
    let Ok(message) = CString::new(message) else {
        return;
    };
    // SAFETY: `g_log` is variadic; the `%s` format consumes exactly one
    // `const char *`, and both the domain and the message are
    // NUL-terminated buffers that outlive the call.
    unsafe {
        glib_sys::g_log(
            c"libpinyin".as_ptr(),
            glib_sys::G_LOG_LEVEL_WARNING,
            c"%s".as_ptr(),
            message.as_ptr(),
        );
    }
}

/// `g_strconcat(first, second, NULL)` over two C strings, either NULL: a
/// NULL `first` answers NULL and a NULL `second` ends the list, as in the
/// pin's bigram phrase (`pinyin.cpp:830`).
///
/// # Safety
///
/// Each argument is NULL or a NUL-terminated string.
pub(crate) unsafe fn strconcat_pair(first: *const c_char, second: *const c_char) -> *mut c_char {
    // SAFETY: The caller guarantees both are NULL or NUL-terminated; the
    // list ends with NULL, and `g_strconcat` answers NULL for a NULL first
    // argument.
    unsafe { glib_sys::g_strconcat(first, second, ptr::null::<c_char>()) }
}

/// `g_strjoinv(separator, strings)` over `items`, each a text and the byte
/// that may follow it: the pin's join of a pronunciation's key strings,
/// each a spelling and its tone digit (`pinyin.cpp:726-733`). One buffer
/// holds every element NUL-terminated, and the array holds a pointer to
/// each and the terminating NULL. Both are sized before they are filled,
/// so no element and no terminator reallocates them. They are this call's
/// own temporaries; only the joined string, which GLib allocates, is
/// handed out.
pub(crate) fn strjoinv<'a>(
    separator: &CStr,
    items: impl Iterator<Item = (&'a str, Option<u8>)> + Clone,
) -> *mut c_char {
    let element_len =
        |(text, suffix): (&str, Option<u8>)| text.len() + usize::from(suffix.is_some()) + 1;
    let (count, size) = items
        .clone()
        .fold((0_usize, 0_usize), |(count, size), item| {
            (count + 1, size + element_len(item))
        });
    let mut bytes = Vec::with_capacity(size);
    for (text, suffix) in items.clone() {
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend(suffix);
        bytes.push(0);
    }
    // The buffer is complete; each pointer is taken after its bytes are
    // written.
    let base = bytes.as_ptr();
    let mut array: Vec<*mut c_char> = Vec::with_capacity(count + 1);
    let mut offset = 0;
    for item in items {
        array.push(base.wrapping_add(offset).cast_mut().cast());
        offset += element_len(item);
    }
    array.push(ptr::null_mut());
    // SAFETY: `array` is a NULL-terminated array of pointers to the
    // NUL-terminated strings in `bytes`, which outlives the call;
    // `g_strjoinv` only reads them.
    unsafe { glib_sys::g_strjoinv(separator.as_ptr(), array.as_mut_ptr()) }
}

/// C's `FILE`, behind a pointer only.
#[repr(C)]
struct CFile {
    _opaque: [u8; 0],
}

#[cfg(target_os = "linux")]
unsafe extern "C" {
    // `extern FILE *stderr;` (glibc and musl `stdio.h`).
    static mut stderr: *mut CFile;
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    // `#define stderr __stderrp` (macOS `stdio.h`, Apple Libc).
    #[link_name = "__stderrp"]
    static mut stderr: *mut CFile;
}

#[cfg(windows)]
unsafe extern "C" {
    // `#define stderr (__acrt_iob_func(2))` (UCRT `corecrt_wstdio.h`).
    fn __acrt_iob_func(index: core::ffi::c_uint) -> *mut CFile;
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
compile_error!("no declaration of the C library's `stderr` object for this target");

unsafe extern "C" {
    fn fputs(text: *const c_char, stream: *mut CFile) -> core::ffi::c_int;
}

/// Writes the pieces of one line to C `stderr` with `fputs`: the stream that the pin's
/// glue writes with `fprintf(stderr, …)`. A piece ends at its first NUL, as a `%s`
/// argument does.
fn stderr_line(pieces: &[&[u8]]) {
    let mut line = Vec::new();
    for piece in pieces {
        let end = piece
            .iter()
            .position(|&byte| byte == 0)
            .unwrap_or(piece.len());
        line.extend_from_slice(&piece[..end]);
    }
    line.push(0);
    #[cfg(not(windows))]
    // SAFETY: the C library initialises `stderr` before `main`, and nothing here
    // assigns it.
    let stream = unsafe { stderr };
    #[cfg(windows)]
    // SAFETY: index 2 is the UCRT's standard error stream, which the runtime keeps
    // for the lifetime of the process.
    let stream = unsafe { __acrt_iob_func(2) };
    // SAFETY: `line` ends with the NUL pushed above and holds no other NUL, and
    // `stream` is the C library's open standard error stream.
    unsafe { fputs(line.as_ptr().cast(), stream) };
}

/// The bytes of `path` as the pin's `%s` writes its file name. Unix keeps the bytes.
/// Windows gives the encoded bytes of the path, which are UTF-8 for a well-formed name.
fn path_bytes(path: &std::path::Path) -> &[u8] {
    path.as_os_str().as_encoded_bytes()
}

/// The init's `load %s failed!` for a `table.conf` that the load refused
/// (`pinyin.cpp:338`). The path is `g_build_filename(system_dir, "table.conf")`, and the
/// empty path for a NULL system directory.
pub(crate) fn stderr_load_failed(table_conf: &std::path::Path) {
    stderr_line(&[b"load ", path_bytes(table_conf), b" failed!\n"]);
}

#[cfg(target_os = "linux")]
// `LC_NUMERIC` is 1 in glibc `bits/locale.h` (`__LC_NUMERIC`) and in musl `locale.h`.
const LC_NUMERIC: c_int = 1;

#[cfg(any(target_os = "macos", windows))]
// `#define LC_NUMERIC 4` (macOS `locale.h`, UCRT `locale.h`).
const LC_NUMERIC: c_int = 4;

unsafe extern "C" {
    fn setlocale(category: c_int, locale: *const c_char) -> *mut c_char;
    fn fopen(filename: *const c_char, mode: *const c_char) -> *mut CFile;
    fn fclose(stream: *mut CFile) -> c_int;
}

/// `SystemTableInfo2::load("")` for a NULL system directory, whose
/// `g_build_filename(NULL, "table.conf", NULL)` is `""` (`pinyin.cpp:335-337`):
/// `setlocale(LC_NUMERIC, "C")`, then the failed `fopen("", "r")` and its
/// `open  failed.` line (`table_info.cpp:197-202`). The locale stays `"C"`, as the pin
/// leaves it on this return.
pub(crate) fn stderr_empty_table_conf() {
    // SAFETY: both arguments are NUL-terminated literals; `setlocale` only reads them.
    unsafe { setlocale(LC_NUMERIC, c"C".as_ptr()) };
    // SAFETY: both arguments are NUL-terminated literals; `fopen` only reads them.
    let stream = unsafe { fopen(c"".as_ptr(), c"r".as_ptr()) };
    // An empty path names no file (POSIX `open`: ENOENT), so the pin's load returns
    // here. A C library that opened it gets its stream back, unread.
    if !stream.is_null() {
        // SAFETY: `stream` is the open stream `fopen` answered, closed once.
        unsafe { fclose(stream) };
    }
    stderr_line(&[b"open ", b"", b" failed.\n"]);
}

/// Writes the line of the pin's glue for `event`, when the library reports it, so the
/// lines keep the pin's order on the stream.
pub(crate) fn stderr_event(event: oxpinyin::editor::Event<'_>) {
    match event {
        // `mmap %s failed!`
        oxpinyin::editor::Event::MapFailed { path } => {
            stderr_line(&[b"mmap ", path_bytes(path), b" failed!\n"]);
        }
        // `rename %s to %s failed.`
        oxpinyin::editor::Event::RenameFailed { from, to } => {
            stderr_line(&[
                b"rename ",
                path_bytes(from),
                b" to ",
                path_bytes(to),
                b" failed.\n",
            ]);
        }
    }
}

/// `g_utf8_to_ucs4` of a nullable C string, as the glue calls it (`pinyin.cpp:1397`,
/// `zhuyin.cpp:918`): NULL or rejected bytes give `None`, and an empty string gives an
/// empty phrase.
pub(crate) fn utf8_to_ucs4(
    input: Option<&std::ffi::CStr>,
) -> Option<oxpinyin::dictionary::PhraseText> {
    oxpinyin::dictionary::PhraseText::from_text_bytes(input?.to_bytes())
}

// _compute_prefixes calls g_utf8_to_ucs4 (pinyin.cpp:1397–1398, zhuyin.cpp:918). A NULL
// prefix dereferences NULL at gutf8.c:950. See the “NULL prediction prefix” divergence.
/// A nonempty C prefix as phrase text. Empty or rejected input gives `None`.
pub(crate) fn prefix_text(
    prefix: Option<&std::ffi::CStr>,
) -> Option<oxpinyin::dictionary::PhraseText> {
    utf8_to_ucs4(prefix).filter(|text| !text.is_empty())
}

/// A nullable C filename as the path that opens it. Unix keeps the bytes. Windows
/// decodes UTF-8 and replaces invalid input with U+FFFD, because its C paths are UTF-8.
pub(crate) fn filename(input: Option<&std::ffi::CStr>) -> Option<std::path::PathBuf> {
    let bytes = input?.to_bytes();
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        Some(std::path::PathBuf::from(std::ffi::OsStr::from_bytes(bytes)))
    }
    #[cfg(not(unix))]
    {
        Some(std::path::PathBuf::from(
            String::from_utf8_lossy(bytes).into_owned(),
        ))
    }
}

#[cfg(test)]
mod tests;
