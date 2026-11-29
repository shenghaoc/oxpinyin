use super::*;
use std::ffi::CString;

/// The newline a native text-mode `fopen("w")` writes: CRLF on Windows, LF on Unix.
/// The pin's `user.conf` and generated text tables inherit it.
const TEXT_NEWLINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

fn file(bytes: &[u8]) -> (tempfile::TempDir, CString) {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("table.conf");
    std::fs::write(&path, bytes).expect("write");
    let name = std::ffi::CString::new(crate::dictionary::io::path_to_bytes(&path)).expect("c path");
    (dir, name)
}

// 074a2219 table_info.cpp:208–257 scans the header fields and six-word rows across whitespace.
#[test]
fn the_system_reader_follows_the_scanner() {
    let (_dir, name) = file(
        b"binary format version:7 model data version:14\nlambda parameter:0x1p-1\n\
              source table format:pinyin\ndatabase format:BerkeleyDB\n\
              default GB_DICTIONARY a b\nc SYSTEM_FILE\naddon 4 x",
    );
    let mut reader = SystemTableInfoReader::open(&name).expect("open");
    assert_eq!(reader.binary_format_version(), Scanned::Assigned(7));
    assert_eq!(reader.model_data_version(), Scanned::Assigned(14));
    assert_eq!(reader.lambda_parameter(), Scanned::Assigned(0.5));
    assert_eq!(reader.source_table_format(), Scanned::Assigned(c"pinyin"));
    assert_eq!(reader.database_format(), Scanned::Assigned(c"BerkeleyDB"));
    assert!(!reader.eof());
    assert_eq!(
        reader.table_row(),
        Some([
            c"default",
            c"GB_DICTIONARY",
            c"a",
            c"b",
            c"c",
            c"SYSTEM_FILE"
        ])
    );
    assert_eq!(reader.table_row(), None);
    assert!(reader.eof());
    reader.finish();
}

// Register row 79 keeps only the value assigned by the current format directive.
#[test]
fn a_missing_directive_does_not_supply_the_previous_word() {
    let (_dir, name) = file(b"source table format:zhuyin\nlambda parameter:1\n");
    let mut reader = SystemTableInfoReader::open(&name).expect("open");
    assert_eq!(reader.source_table_format(), Scanned::Assigned(c"zhuyin"));
    assert_eq!(reader.database_format(), Scanned::Unassigned);
}

// 074a2219 table_info.cpp:228 limits the source-format word to 255 bytes.
#[test]
fn words_are_cut_at_255_bytes_and_read_as_c_strings() {
    let mut bytes = b"source table format:".to_vec();
    bytes.extend(std::iter::repeat_n(b'x', 300));
    let (_dir, name) = file(&bytes);
    let mut reader = SystemTableInfoReader::open(&name).expect("open");
    assert_eq!(
        reader
            .source_table_format()
            .assigned()
            .map(CStr::count_bytes),
        Some(255)
    );
}

// 074a2219 table_info.cpp:338–359 allows EOF at the optional database and counter fields.
#[test]
fn the_user_reader_reports_end_of_input() {
    let (_dir, name) = file(b"binary format version:7\nmodel data version:14\n");
    let mut reader = UserTableInfoReader::open(&name).expect("open");
    assert_eq!(reader.binary_format_version(), Scanned::Assigned(7));
    assert_eq!(reader.model_data_version(), Scanned::Assigned(14));
    assert_eq!(reader.database_format(), Scanned::Eof);
    assert_eq!(reader.open_counter(), Scanned::Eof);
    reader.finish();
}

// 074a2219 table_info.cpp:352–357 consumes the scanned token but compares its C-string prefix.
#[test]
fn a_nul_ends_the_token_strcmp_sees() {
    let (_dir, name) = file(b"database format:BerkeleyDB\0junk\nopen counter:3\n");
    let mut reader = UserTableInfoReader::open(&name).expect("open");
    assert_eq!(reader.database_format(), Scanned::Assigned(c"BerkeleyDB"));
    assert_eq!(reader.open_counter(), Scanned::Assigned(3));
}

// 074a2219 table_info.cpp:330–334 returns false when the user marker cannot open.
#[test]
fn opening_a_missing_file_fails() {
    let dir = tempfile::tempdir().expect("tempdir");
    let name = std::ffi::CString::new(crate::dictionary::io::path_to_bytes(
        &dir.path().join("absent"),
    ))
    .expect("c path");
    assert!(UserTableInfoReader::open(&name).is_err());
}

// 074a2219 table_info.cpp:377–397 writes four signed/text fields and refuses a failed open.
#[test]
fn the_writer_prints_the_four_lines() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("user.conf");
    let name = std::ffi::CString::new(crate::dictionary::io::path_to_bytes(&path)).expect("c path");
    let fields = UserTableInfoFields {
        binary_format_version: -1,
        model_data_version: 14,
        database_format: c"KyotoCabinet",
        open_counter: 3,
    };
    assert!(save_user_table_info(&name, &fields));
    let newline = TEXT_NEWLINE;
    let expected = format!(
        "binary format version:-1{newline}model data version:14{newline}database format:KyotoCabinet{newline}open counter:3{newline}"
    );
    assert_eq!(std::fs::read(&path).expect("read"), expected.as_bytes());
    let missing = std::ffi::CString::new(crate::dictionary::io::path_to_bytes(
        &dir.path().join("absent/user.conf"),
    ))
    .expect("c path");
    assert!(!save_user_table_info(&missing, &fields));
}

// 074a2219 table_info.cpp:160 uses the host atoi conversion.
#[test]
fn atoi_is_the_host_conversion() {
    for (input, expected) in [(c"4", 4), (c" 12abc", 12), (c"abc", 0), (c"-1", -1)] {
        assert_eq!(atoi(input), expected);
    }
}

// Rust Windows filename handling preserves CJK and lone UTF-16 surrogates through native calls.
#[cfg(windows)]
#[test]
fn windows_config_paths_keep_cjk_and_lone_surrogates() {
    use std::os::windows::ffi::OsStringExt as _;
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("目录");
    std::fs::create_dir(&dir).unwrap();
    let fields = UserTableInfoFields {
        binary_format_version: 7,
        model_data_version: 14,
        database_format: c"Tkrzw",
        open_counter: 0,
    };
    for name in [
        std::ffi::OsString::from("用户.conf"),
        std::ffi::OsString::from_wide(&[0xd800, 0x7528]),
    ] {
        let path = dir.join(name);
        assert!(save_user_table_info(&path, &fields));
        let mut reader = UserTableInfoReader::open(&path).unwrap();
        assert_eq!(reader.binary_format_version(), Scanned::Assigned(7));
        reader.finish();
        crate::dictionary::io::unlink(&path);
        assert!(!path.exists());
    }
}

mod numeric_locale {
    // Nextest must run each test in its own process to isolate the process locale.
    #![expect(
        unsafe_code,
        reason = "queries and restores the process numeric locale"
    )]

    use std::ffi::{CStr, CString};
    use std::ptr;

    use libc::{LC_NUMERIC, setlocale};

    fn numeric_locale() -> CString {
        // SAFETY: a NULL locale queries LC_NUMERIC. Nextest runs this test in its own
        // process with no other locale-changing threads; copy libc's string before
        // the next setlocale call can invalidate it.
        let name = unsafe { setlocale(LC_NUMERIC, ptr::null()) };
        assert!(!name.is_null(), "LC_NUMERIC query failed");
        // SAFETY: the successful query returns a NUL-terminated libc string
        // and no intervening call or other thread can invalidate it.
        unsafe { CStr::from_ptr(name) }.to_owned()
    }

    struct RestoreNumericLocale(CString);

    impl Drop for RestoreNumericLocale {
        fn drop(&mut self) {
            // SAFETY: the saved name came from a successful LC_NUMERIC query
            // in this process, is NUL-terminated, and remains alive for the
            // call. The only test owns all locale changes, including unwind.
            unsafe { setlocale(LC_NUMERIC, self.0.as_ptr()) };
        }
    }

    // Register row 39 and 074a2219 table_info.cpp:197–203 leave LC_NUMERIC at C after failed open.
    #[test]
    fn a_failed_init_leaves_lc_numeric_at_c() {
        let _restore = RestoreNumericLocale(numeric_locale());
        let utf8_locale = if cfg!(windows) { c".UTF-8" } else { c"C.UTF-8" };
        // SAFETY: the literal is NUL-terminated and outlives the call. No
        // other test or thread in this process can change the locale.
        let installed = unsafe { setlocale(LC_NUMERIC, utf8_locale.as_ptr()) };
        assert!(
            !installed.is_null(),
            "missing input: {utf8_locale:?} locale"
        );
        #[cfg(not(windows))]
        assert_eq!(numeric_locale().as_c_str(), utf8_locale);
        // UCRT expands .UTF-8 to the current language and UTF-8 code page.
        #[cfg(windows)]
        assert_ne!(numeric_locale().as_c_str(), c"C");

        assert!(super::SystemTableInfoReader::open(c"table.conf").is_err());
        assert_eq!(numeric_locale().as_c_str(), c"C");
    }
}
