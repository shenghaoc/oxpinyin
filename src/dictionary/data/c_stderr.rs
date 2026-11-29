//! Emits library diagnostics on the C standard error stream.

// The diagnostics use the pin's fprintf(stderr, …) call through crate::dictionary::io.

use std::path::Path;

/// The init's `load %s failed!` for a `table.conf` that
/// `SystemTableInfo2::load` refused (074a2219 `pinyin.cpp:338`,
/// `zhuyin.cpp:282`), naming `system_dir/table.conf` as `g_build_filename`
/// spells it; `None` for a NULL system dir, whose name is `""`.
#[cfg(any(test, feature = "unstable-abi"))]
pub fn table_conf_load_failed(system_dir: Option<&Path>) {
    crate::dictionary::io::diagnostic::report_load_failed(&crate::dictionary::io::build_c_string(
        system_dir,
        Some("table.conf"),
    ));
}

/// `mmap %s failed!`: `MemoryChunk::mmap` refused `path`. Every caller the
/// pin has writes it: the init's library loop and the library load calls
/// (`pinyin.cpp:256`, `:290`; `zhuyin.cpp:200`, `:234`), the save's
/// `_write_files` (`pinyin.cpp:956`, `zhuyin.cpp:589`) and `mask_out`
/// (`pinyin.cpp:1265`, `zhuyin.cpp:800`). The pin carries on with an empty
/// chunk and dies reading it; the line is all of its output.
pub(crate) fn mmap_failed(path: &Path) {
    crate::dictionary::io::diagnostic::report_mmap_failed(&crate::dictionary::io::c_string(
        path.as_os_str(),
    ));
}

/// A save's failed rename of `tmp` to `final_path`, as the pin's
/// `_rename_files` (`pinyin.cpp:1061-1123`) or `zhuyin_save`
/// (`zhuyin.cpp:611-689`) writes it.
pub(crate) fn rename_failed(tmp: &Path, final_path: &Path) {
    crate::dictionary::io::diagnostic::report_rename_failed(
        &crate::dictionary::io::c_string(tmp.as_os_str()),
        &crate::dictionary::io::c_string(final_path.as_os_str()),
    );
}

#[cfg(test)]
mod tests;
