use crate::dictionary::data::phrase_library::writes_null_chunk_line;
use std::path::Path;

/// The newline a native text-mode `fopen("w")` writes: CRLF on Windows, LF on Unix.
/// The pin's `user.conf` and generated text tables inherit it.
const TEXT_NEWLINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

// Rust contract: the mmap diagnostic depends on the host directory probe.
#[rstest::rstest]
#[case::readable(true)]
#[case::unreadable(false)]
fn directory_chunk_diagnostic(#[case] readable: bool) {
    let directory = Path::new("/scratch/sys-1");
    let mut calls = 0;
    let writes = writes_null_chunk_line(directory, |path| {
        calls += 1;
        assert_eq!(path, directory);
        readable
    });
    let probes = crate::dictionary::io::chunk::opens_directories();
    assert_eq!(calls, usize::from(probes));
    // Where the loader cannot open a directory, the open fails and the line is written.
    assert_eq!(writes, !probes || !readable);
}

use crate::editor::PINYIN_DEFAULT_OPTION_WORD as WORD;
use crate::editor::runtime::OpenError;
use crate::editor::{Context, Pinyin};

// Rust contract: the open error names the cause and the path of `table.conf`.
#[test]
fn missing_system_dir_carries_the_runtime_error() {
    let root = tempfile::Builder::new()
        .prefix("oxpinyin-missing-")
        .tempdir()
        .expect("temp dir");
    let dir = root.path().join("system");
    let failure =
        crate::editor::tests::test_fixture::open_with::<crate::editor::Pinyin>(&dir, None, WORD)
            .err()
            .expect("a missing system dir cannot open");
    let error = &failure;
    assert!(
        matches!(
            error,
            OpenError::TableConf {
                cause: crate::editor::runtime::TableConfError::Unopenable,
                path,
            } if *path == dir.join("table.conf")
        ),
        "got {error:?}"
    );
}

// Rust contract: the open error's text keeps the dictionary and model details.
#[test]
fn init_warning_keeps_dictionary_and_model_details() {
    use crate::dictionary::data::phrase_library::LibraryError;
    use crate::dictionary::data::{DictError, LmError, TableError};
    use crate::dictionary::store::StoreError;

    let cases = [
        (
            OpenError::Dict(Box::new(DictError::Table(TableError::Store(
                StoreError::Backend("dictionary backend failed".into()),
            )))),
            "dictionary error: table error: store error: store error: dictionary backend failed",
        ),
        (
            OpenError::Dict(Box::new(DictError::Library(LibraryError::Unmappable {
                path: "system/gb_char.bin".into(),
                cause: Box::new(LibraryError::Format("chunk shorter than its header".into())),
            }))),
            "dictionary error: phrase library error: phrase library format error: chunk shorter than its header",
        ),
        (
            OpenError::Lm(Box::new(LmError::Table(TableError::Store(
                StoreError::Backend("model backend failed".into()),
            )))),
            "language model error: table error: store error: store error: model backend failed",
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error.to_string(), expected);
    }
}

#[cfg(unix)]
use super::RemapStep;
#[cfg(unix)]
use crate::dictionary::data::phrase_library::PhraseLibrary;
#[cfg(unix)]
use crate::dictionary::data::phrase_library::{ChunkItem, build_chunk};
use crate::dictionary::ucs4::PhraseText;
use crate::dictionary::user::toned_key;
#[cfg(unix)]
use crate::input::parser::PhoneticKey;
use crate::input::syllable_key::SyllableKey;

const GB: u8 = 1;
const GBK: u8 = 2;

/// A context over the committed mini tables of this build's backend,
/// with a user directory of its own.
fn open(user: &Path) -> Context<Pinyin> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/w3");
    let extension = crate::__internal::DEFAULT_STORE_EXT;
    crate::editor::tests::test_fixture::open_with::<crate::editor::Pinyin>(
        &root.join(extension),
        Some(user),
        WORD,
    )
    .expect("committed backend fixtures")
}

/// The first token of `library` and its text.
fn first_item<F: crate::editor::flavor::Flavor>(
    ctx: &Context<F>,
    library: u8,
) -> (u32, PhraseText) {
    let token = crate::dictionary::vocab::phrase_index_make_token(library, 1);
    let dict = ctx.runtime.dict();
    let text = dict.token_text(token).expect("text");
    (token, PhraseText::from(text.as_str().expect("scalar text")))
}

/// Imports `token`'s text under a reading of `tone` the chunk does not
/// hold, and arms `m_modified` as `pinyin_end_add_phrases` does
/// (`pinyin.cpp:658`).
fn import<F: crate::editor::flavor::Flavor>(
    ctx: &mut Context<F>,
    library: u8,
    token: u32,
    text: &PhraseText,
    tone: u8,
) {
    let syllable = SyllableKey::from_text("a").expect("syllable").index();
    let length = text.char_count().expect("character count");
    let keys = vec![toned_key(syllable, tone).expect("key"); length];
    ctx.runtime
        .user_store_mut()
        .add_system_phrase_in(library, Some(token), text, &keys, Some(7))
        .expect("import");
    ctx.runtime.user_store_mut().mark_modified();
}

/// The readings the session holds for `token` beyond the chunk's own.
fn readings<F: crate::editor::flavor::Flavor>(ctx: &Context<F>, token: u32) -> usize {
    ctx.runtime
        .dict()
        .live_items()
        .read(token, |item| item.n_pronunciations())
        .found()
        .unwrap_or(0)
}

// 074a2219 pinyin.cpp:1260–1294 visits each library and journal in order.
#[test]
fn mask_out_preserves_the_first_fault_and_its_effects() {
    let scratch = tempfile::tempdir().unwrap();
    let system = system_with_gbk_naming_no_user_file(scratch.path());
    let conf = system.join("table.conf");
    let text = std::fs::read_to_string(&conf).unwrap();
    std::fs::write(
        &conf,
        text.replace(
            "gbk_char.bin NULL SYSTEM_FILE",
            "gbk_char.bin gbk_char.dbin SYSTEM_FILE",
        ),
    )
    .unwrap();
    let user = scratch.path().join("user");
    std::fs::create_dir(&user).unwrap();
    let mut ctx = crate::editor::tests::test_fixture::open_with::<crate::editor::Pinyin>(
        &system,
        Some(&user),
        WORD,
    )
    .unwrap();
    let mut payload = 4_u32.to_le_bytes().to_vec();
    payload.extend_from_slice(&0x0100_0001_u32.to_le_bytes());
    payload.extend_from_slice(&[4, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    std::fs::write(
        user.join("gb_char.dbin"),
        crate::dictionary::data::chunk_format::build_memory_chunk(&payload).unwrap(),
    )
    .unwrap();
    {
        use std::io::{Read, Seek, SeekFrom, Write};
        let mut merged = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(system.join("merged.bin"))
            .unwrap();
        let mut checksum = [0_u8; 4];
        merged.seek(SeekFrom::Start(4)).unwrap();
        merged.read_exact(&mut checksum).unwrap();
        merged.seek(SeekFrom::Start(4)).unwrap();
        merged.write_all(&checksum.map(|byte| !byte)).unwrap();
    }
    let result = crate::util::tests::pin_site_of(|| {
        ctx.mask_out(0, 0, &mut crate::editor::tests::test_fixture::print_event)
    });
    assert_eq!(result, Err("phrase_index_logger.h:202".to_owned()));
}

// 074a2219 pinyin.cpp:963–971 skips unloaded libraries on save.
#[test]
fn unload_then_save_leaves_the_unloaded_librarys_log_alone() {
    let user = tempfile::tempdir().expect("user dir");
    let mut ctx = open(user.path());
    let (gb, gb_text) = first_item(&ctx, GB);
    let (gbk, gbk_text) = first_item(&ctx, GBK);
    import(&mut ctx, GB, gb, &gb_text, 1);
    import(&mut ctx, GBK, gbk, &gbk_text, 1);
    assert_eq!(
        ctx.save_user(&mut crate::editor::tests::test_fixture::print_event),
        Ok(())
    );
    let gb_log = user.path().join("gb_char.dbin");
    let gbk_log = user.path().join("gbk_char.dbin");
    let saved_gb = std::fs::read(&gb_log).expect("gb log");
    let saved_gbk = std::fs::read(&gbk_log).expect("gbk log");
    import(&mut ctx, GB, gb, &gb_text, 2);
    import(&mut ctx, GBK, gbk, &gbk_text, 2);
    let with_unsaved = readings(&ctx, gbk);
    assert!(ctx.unload_phrase_library(GBK));
    assert_eq!(readings(&ctx, gbk), 0, "unload drops the sub-index");
    assert_eq!(
        ctx.save_user(&mut crate::editor::tests::test_fixture::print_event),
        Ok(())
    );
    assert_eq!(
        std::fs::read(&gbk_log).expect("gbk log"),
        saved_gbk,
        "the save skips the unloaded library (`pinyin.cpp:928-933`)"
    );
    assert_ne!(
        std::fs::read(&gb_log).expect("gb log"),
        saved_gb,
        "the loaded library is saved"
    );
    assert!(ctx.load_phrase_library(GBK, &mut crate::editor::tests::test_fixture::print_event));
    assert_eq!(readings(&ctx, gbk), with_unsaved - 1);
    assert!(!ctx.load_phrase_library(GBK, &mut crate::editor::tests::test_fixture::print_event));
}

// 074a2219 pinyin.cpp:448-457: the load answers `false` past the sixteen
// libraries and asserts on a row of any other type than a system or a user file.
#[test]
fn the_library_file_type_answers_the_load_assert() {
    use crate::dictionary::FileType;
    let user = tempfile::tempdir().expect("user dir");
    let mut ctx = open(user.path());
    assert_eq!(ctx.phrase_library_file_type(0), Some(FileType::NotUsed));
    assert_eq!(ctx.phrase_library_file_type(GB), Some(FileType::SystemFile));
    assert_eq!(ctx.phrase_library_file_type(7), Some(FileType::UserFile));
    assert_eq!(
        ctx.phrase_library_file_type(8),
        Some(FileType::NotUsed),
        "a row table.conf does not name"
    );
    assert_eq!(ctx.phrase_library_file_type(16), None);
    assert!(!ctx.load_phrase_library(16, &mut crate::editor::tests::test_fixture::print_event));
    assert!(ctx.unload_phrase_library(GBK));
    assert!(ctx.load_phrase_library(GBK, &mut crate::editor::tests::test_fixture::print_event));
}

#[test]
#[should_panic(expected = "the pin asserts at pinyin.cpp:457")]
fn a_load_of_an_unused_row_asserts() {
    let user = tempfile::tempdir().expect("user dir");
    let mut ctx = open(user.path());
    let _ = ctx.load_phrase_library(0, &mut crate::editor::tests::test_fixture::print_event);
}

// 074a2219 phrase_index.h:628-635 and pinyin.cpp:1859: an accepted increment
// adds to the total that candidate ranking divides by, and an unloaded
// library takes its share out of it. The facade adds the delta before the
// library answers (`:633-634`), so a loaded library that takes no delta
// leaves it in the total, and a library with no sub-index fails first (`:631-632`).
#[test]
fn the_unigram_total_follows_increments_and_loaded_libraries() {
    use crate::editor::AddUnigramError;
    let user = tempfile::tempdir().expect("user dir");
    let mut ctx = open(user.path());
    let (token, _) = first_item(&ctx, GBK);
    let total = ctx.unigram_total();
    assert!(total > 0);
    assert_eq!(ctx.add_unigram_frequency(token, 9), Ok(()));
    assert_eq!(ctx.unigram_total(), total + 9);
    assert!(ctx.unload_phrase_library(GBK));
    assert!(ctx.unigram_total() < total);
    let unloaded = ctx.unigram_total();
    assert_eq!(
        ctx.add_unigram_frequency(token, 9),
        Err(AddUnigramError::NoItem)
    );
    assert_eq!(ctx.unigram_total(), unloaded);
    // A slot that holds no item, then a delta that the library's `guint32` total
    // cannot take: each leaves its delta in the facade total, which wraps at 32 bits
    // (`unloaded + 5 + u32::MAX` = `unloaded + 4`).
    let (gb, _) = first_item(&ctx, GB);
    let absent = (u32::from(GB) << 24) | 0xFFFE;
    assert_eq!(
        ctx.add_unigram_frequency(absent, 5),
        Err(AddUnigramError::NoItem)
    );
    assert_eq!(ctx.unigram_total(), unloaded + 5);
    assert_eq!(
        ctx.add_unigram_frequency(gb, u32::MAX),
        Err(AddUnigramError::TotalOverflow)
    );
    assert_eq!(ctx.unigram_total(), unloaded + 4);
}

// Rust contract: reloading a saved library restores its live readings.
#[test]
fn unload_then_reload_restores_the_saved_library() {
    let user = tempfile::tempdir().expect("user dir");
    let mut ctx = open(user.path());
    let (gbk, text) = first_item(&ctx, GBK);
    import(&mut ctx, GBK, gbk, &text, 1);
    assert_eq!(
        ctx.save_user(&mut crate::editor::tests::test_fixture::print_event),
        Ok(())
    );
    let saved = readings(&ctx, gbk);
    assert!(saved > 0);
    // The pin unloads only GBK (`pinyin.cpp:468-470`): another library answers
    // `false` and stays.
    assert!(!ctx.unload_phrase_library(GB));
    assert!(ctx.runtime.dict().library_visible(GB));
    for _ in 0..2 {
        assert!(ctx.unload_phrase_library(GBK));
        assert!(!ctx.runtime.dict().library_visible(GBK));
        assert!(ctx.load_phrase_library(GBK, &mut crate::editor::tests::test_fixture::print_event));
        assert_eq!(readings(&ctx, gbk), saved);
    }
}

// Rust contract: a reload with an unreadable journal uses the system chunk.
#[test]
fn reload_after_an_unreadable_log_loads_the_system_chunk_alone() {
    let user = tempfile::tempdir().expect("user dir");
    let mut ctx = open(user.path());
    let (gbk, text) = first_item(&ctx, GBK);
    let original_readings = readings(&ctx, gbk);
    import(&mut ctx, GBK, gbk, &text, 1);
    assert_eq!(
        ctx.save_user(&mut crate::editor::tests::test_fixture::print_event),
        Ok(())
    );
    assert!(readings(&ctx, gbk) > original_readings);
    let log = user.path().join("gbk_char.dbin");
    for unreadable in [None, Some(&b"abc"[..])] {
        assert!(ctx.unload_phrase_library(GBK));
        match unreadable {
            None => std::fs::remove_file(&log).expect("remove log"),
            Some(bytes) => std::fs::write(&log, bytes).expect("short log"),
        }
        assert!(ctx.load_phrase_library(GBK, &mut crate::editor::tests::test_fixture::print_event));
        assert_eq!(
            readings(&ctx, gbk),
            original_readings,
            "the system chunk alone"
        );
    }
}

/// The committed mini tables, copied, with the GBK row naming no user
/// file: `default GBK_DICTIONARY gbk_char.table gbk_char.bin NULL
/// SYSTEM_FILE`.
fn system_with_gbk_naming_no_user_file(scratch: &Path) -> std::path::PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/w3");
    let committed = root.join(crate::__internal::DEFAULT_STORE_EXT);
    let system = scratch.join("system");
    std::fs::create_dir_all(&system).expect("system dir");
    for entry in std::fs::read_dir(committed).expect("committed fixtures") {
        let entry = entry.expect("fixture entry");
        if entry.file_type().expect("file type").is_file() {
            std::fs::copy(entry.path(), system.join(entry.file_name()))
                .expect("copy a fixture file");
        }
    }
    let conf = system.join("table.conf");
    let text = std::fs::read_to_string(&conf).expect("table.conf");
    let row = "gbk_char.bin gbk_char.dbin SYSTEM_FILE";
    assert!(text.contains(row), "the committed GBK row");
    std::fs::write(&conf, text.replace(row, "gbk_char.bin NULL SYSTEM_FILE"))
        .expect("write table.conf");
    system
}

// 074a2219 pinyin.cpp:246–264 maps the explicit library even without a user file.
#[cfg(unix)]
#[test]
fn a_reload_maps_a_system_row_that_names_no_user_file() {
    let scratch = tempfile::tempdir().expect("scratch");
    let system = system_with_gbk_naming_no_user_file(scratch.path());
    let mut ctx =
        crate::editor::tests::test_fixture::open_with::<crate::editor::Pinyin>(&system, None, WORD)
            .expect("opens");
    let visible = |ctx: &Context<Pinyin>| ctx.runtime.dict().library_visible(GBK);
    let mapped_total = |ctx: &Context<Pinyin>| {
        ctx.runtime
            .dict()
            .system()
            .libraries()
            .library(u32::from(GBK) << 24)
            .map(PhraseLibrary::total_freq)
    };
    let shipped = mapped_total(&ctx).expect("the GBK library is mapped");
    assert_ne!(shipped, 7);

    let runtime = &ctx.runtime;
    let mut walk = runtime.begin_system_remap();
    let mut mask_loop = Vec::new();
    while let Some(step) = runtime.remap_next(&mut walk) {
        if let RemapStep::Mapped(index) = step {
            mask_loop.push(index);
        }
    }
    assert!(mask_loop.contains(&GB) && !mask_loop.contains(&GBK));

    assert!(ctx.unload_phrase_library(GBK));
    assert!(!visible(&ctx));

    let chunk = system.join("gbk_char.bin");
    std::fs::remove_file(&chunk).expect("remove the system file");
    assert!(ctx.load_phrase_library(GBK, &mut crate::editor::tests::test_fixture::print_event));
    assert!(!visible(&ctx), "the remap mapped nothing, so nothing shows");
    assert_eq!(mapped_total(&ctx), Some(shipped));

    let item = ChunkItem {
        phrase: vec![0x4f60],
        unigram: 7,
        prons: vec![(
            vec![PhoneticKey::from_pinyin("ni").expect("key").to_packed()],
            7,
        )],
    };
    std::fs::write(&chunk, build_chunk(&[(1, &item)]).expect("chunk")).expect("repair");
    assert!(ctx.load_phrase_library(GBK, &mut crate::editor::tests::test_fixture::print_event));
    assert!(visible(&ctx));
    assert_eq!(mapped_total(&ctx), Some(7), "the repaired chunk was mapped");
}

mod failed_attachment_fini {
    //! Context finalization closes open tables while an instance still holds
    //! the runtime.

    use crate::dictionary::model::Dictionary as _;

    use crate::editor::PINYIN_DEFAULT_OPTION_WORD;
    use crate::editor::tests::test_fixture::fixture_dir;

    // Rust contract: finish closes attached tables after partial initialization.
    #[rstest::rstest]
    #[case::pinyin("pinyin_index.bin")]
    #[case::phrase("phrase_index.bin")]
    fn context_finish_closes_open_tables_after_a_failed_attachment(#[case] missing: &str) {
        let dir = tempfile::Builder::new()
            .prefix("oxpinyin-missing-index-")
            .tempdir()
            .expect("temp dir");
        for entry in std::fs::read_dir(fixture_dir()).expect("w3 fixture") {
            let entry = entry.expect("w3 entry");
            let name = entry.file_name();
            if name != missing {
                std::fs::copy(entry.path(), dir.path().join(entry.file_name())).expect("copy");
            }
        }
        let mut context = crate::editor::tests::test_fixture::open_with::<crate::editor::Pinyin>(
            dir.path(),
            None,
            PINYIN_DEFAULT_OPTION_WORD,
        )
        .expect("the pin ignores a failed system attach");
        let instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        {
            let runtime = &context.runtime;
            assert_eq!(
                runtime.pinyin_attachment_failed(),
                missing == "pinyin_index.bin"
            );
            assert!(!runtime.attachments_finished());
        }
        context.finish();
        assert!(context.runtime.attachments_finished());
        if missing == "phrase_index.bin" {
            let dict = context.runtime.dict();
            assert!(dict.phrase_span_searches_are_observable());
            assert!(!dict.phrase_span_continues(&[u32::from('你')]));
        }
        context.finish();
        assert!(context.runtime.attachments_finished());
        drop(instance);
        drop(context);
    }
}

mod library_directory {
    //! a system library that is a directory whose reported size
    //! passes `MemoryChunk::mmap`'s header check, so the pin's header `read`
    //! fails and `assert(ret_len == sizeof(length))` aborts it
    //! (`memory_chunk.h:493` at 074a2219). The facade returns the fault at the
    //! point the pin's library loop maps that library, after the pin's preceding
    //! work; the C adapters abort on it.
    //!
    //! The size is the file system's: on one where a directory does not read as a
    //! chunk (`directory_reads_as_a_chunk`), the same directory is row 76's
    //! unmappable library, and each test asserts that outcome
    //! instead.

    use std::path::{Path, PathBuf};

    use crate::editor::tests::test_fixture::fixture_dir;
    use crate::editor::{PINYIN_DEFAULT_OPTION_WORD, ZHUYIN_DEFAULT_OPTION_WORD};

    use crate::{dictionary::data::user_files::SystemVersions, dictionary::user::DictionaryLaw};

    /// A fresh scratch directory for `name` under the temporary directory.
    ///
    /// The directory is a [`tempfile::TempDir`] that this thread keeps until
    /// the test ends: a private system directory outlives the helper that
    /// makes it.
    fn scratch(name: &str) -> PathBuf {
        thread_local! {
            static SCRATCH: std::cell::RefCell<Vec<tempfile::TempDir>> =
                const { std::cell::RefCell::new(Vec::new()) };
        }
        let dir = tempfile::Builder::new()
            .prefix(&format!("oxpinyin-libdir-{name}-"))
            .tempdir()
            .expect("scratch dir");
        let path = dir.path().to_path_buf();
        SCRATCH.with_borrow_mut(|dirs| dirs.push(dir));
        path
    }

    /// A private system directory: every fixture file linked in.
    fn private_system(name: &str) -> PathBuf {
        let dir = scratch(&format!("{name}-system"));
        populate_system(&dir);
        dir
    }

    fn populate_system(dir: &Path) {
        let fixture = fixture_dir();
        std::fs::create_dir_all(dir).expect("system directory");
        for entry in std::fs::read_dir(&fixture).expect("fixture dir") {
            let entry = entry.expect("fixture entry");
            let link = dir.join(entry.file_name());
            #[cfg(unix)]
            std::os::unix::fs::symlink(entry.path(), &link).expect("link a fixture file");
            #[cfg(windows)]
            if let Err(error) = std::os::windows::fs::symlink_file(entry.path(), &link) {
                assert_ne!(
                    error.raw_os_error(),
                    Some(1314),
                    "link a fixture file {}: this process lacks the symbolic-link privilege",
                    link.display()
                );
                panic!("link a fixture file {}: {error}", link.display());
            }
        }
    }

    /// Replaces the system library `file` with a non-empty directory whose entry
    /// name is 25 bytes long (the contract cases' `dir-long` shape).
    fn make_directory(system: &Path, file: &str) {
        let path = system.join(file);
        std::fs::remove_file(&path).expect("unlink the library");
        std::fs::create_dir(&path).expect("directory library");
        std::fs::write(path.join("e".repeat(25)), b"x").expect("fill the directory");
    }

    /// Whether a directory in `system`'s place reads as a chunk here.
    fn reaches_the_assert(system: &Path) -> bool {
        crate::dictionary::data::phrase_library::directory_reads_as_a_chunk(system)
    }

    /// A `.dbin` holding one `MODIFY_HEADER` with a token: the replay's
    /// `next_record` asserts on it (`phrase_index_logger.h:202`). Framed as `MemoryChunk::save` frames it: the payload length and the
    /// word-XOR checksum, little-endian.
    fn plant_header_token_log(user: &Path, file: &str) {
        let mut payload = 4_u32.to_le_bytes().to_vec();
        payload.extend_from_slice(&0x0100_0001_u32.to_le_bytes());
        payload.extend_from_slice(&[4, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let mut checksum = 0_u32;
        for (index, &byte) in payload.iter().enumerate() {
            checksum ^= u32::from(byte) << (8 * (index % 4));
        }
        let mut chunk = u32::try_from(payload.len())
            .expect("short payload")
            .to_le_bytes()
            .to_vec();
        chunk.extend_from_slice(&checksum.to_le_bytes());
        chunk.extend_from_slice(&payload);
        std::fs::write(user.join(file), chunk).expect("write the log");
    }

    /// A conforming profile for `system` in `user`: the marker a save writes,
    /// so neither law's `check_format` wipes it.
    fn conforming_profile(system: &Path, user: &Path) {
        let conf =
            crate::editor::runtime::TableConf::load_from_dir(system).expect("fixture table.conf");
        let mut marker = crate::dictionary::data::user_files::UserTableInfo::conform_to(
            &SystemVersions::from_conf(&conf),
        );
        marker.open_counter = 1;
        assert!(marker.save(user.join("user.conf").as_path()));
    }

    // 074a2219 memory_chunk.h:493 asserts at the directory header read.
    #[test]
    fn init_aborts_where_its_library_loop_maps_the_directory() {
        const NAME: &str = "editor::context::tests::library_directory::init_aborts_where_its_library_loop_maps_the_directory";
        if !crate::dictionary::store::tests::death_test::is_child(NAME) {
            let probe = scratch("init-header-probe");
            if !reaches_the_assert(&probe) {
                return;
            }
        }
        crate::dictionary::store::tests::death_test::assert_aborts_in_tempdir(
            NAME,
            |root| {
                let system = root.join("system");
                let user = root.join("user");
                populate_system(&system);
                std::fs::create_dir(&user).expect("user directory");
                conforming_profile(&system, &user);
                make_directory(&system, "gbk_char.bin");
                plant_header_token_log(&user, "opengram.dbin");
            },
            |root| {
                let system = root.join("system");
                let user = root.join("user");
                let _ = crate::editor::tests::test_fixture::open_with::<crate::editor::Pinyin>(
                    &system,
                    Some(&user),
                    PINYIN_DEFAULT_OPTION_WORD,
                );
            },
            |root| {
                let marker = crate::dictionary::data::user_files::UserTableInfo::load_path(
                    &root.join("user/user.conf"),
                )
                .expect("marker after abort");
                assert_eq!(marker.open_counter, 2);
                assert!(root.join("user/opengram.dbin").is_file());
            },
        );
    }

    // Register row 76 preserves diagnostics before a later mapping fault.
    #[test]
    fn init_reports_a_missing_library_before_opening_the_next_row() {
        fn under<F: crate::editor::flavor::Flavor>() {
            let law = F::DICTIONARY_LAW;
            let system = private_system("inline-mmap");
            let user = scratch("inline-mmap-user");
            conforming_profile(&system, &user);
            let first = system.join("gbk_char.bin");
            let later = system.join("merged.bin");
            std::fs::remove_file(&first).unwrap();
            let mut reported = Vec::new();
            crate::editor::runtime::Runtime::open_with_law_reporting(
                &system,
                Some(&user),
                law,
                &mut |path| {
                    reported.push(path.to_owned());
                    if path == first {
                        std::fs::remove_file(&later).unwrap();
                    }
                },
            )
            .unwrap();
            assert_eq!(reported, [first, later], "{law:?}");
        }
        under::<crate::editor::Pinyin>();
        under::<crate::editor::Zhuyin>();
    }

    // 074a2219 memory_chunk.h:416–429 stops the save after the law's preceding log writes.
    #[rstest::rstest]
    #[case::pinyin(DictionaryLaw::Pinyin, "case_1_pinyin")]
    #[case::zhuyin(DictionaryLaw::Zhuyin, "case_2_zhuyin")]
    fn save_aborts_at_directory_header_read(#[case] law: DictionaryLaw, #[case] case: &str) {
        let name = format!(
            "editor::context::tests::library_directory::save_aborts_at_directory_header_read::{case}"
        );
        if !crate::dictionary::store::tests::death_test::is_child(&name)
            && !reaches_the_assert(&scratch(case))
        {
            return;
        }
        match law {
            DictionaryLaw::Pinyin => save_header_abort::<crate::editor::Pinyin>(&name),
            DictionaryLaw::Zhuyin => save_header_abort::<crate::editor::Zhuyin>(&name),
        };
    }

    fn save_header_abort<F: crate::editor::flavor::Flavor>(name: &str) {
        let law = F::DICTIONARY_LAW;
        crate::dictionary::store::tests::death_test::assert_aborts_in_tempdir(
            name,
            |root| {
                let system = root.join("system");
                let user = root.join("user");
                populate_system(&system);
                std::fs::create_dir(&user).expect("user directory");
                conforming_profile(&system, &user);
            },
            |root| {
                let system = root.join("system");
                let user = root.join("user");
                let mut context = crate::editor::tests::test_fixture::open_with::<F>(
                    &system,
                    Some(&user),
                    if law == DictionaryLaw::Pinyin {
                        PINYIN_DEFAULT_OPTION_WORD
                    } else {
                        ZHUYIN_DEFAULT_OPTION_WORD
                    },
                )
                .expect("open");
                context.runtime.user_store_mut().mark_modified();
                make_directory(&system, "merged.bin");
                let _ = context.save_user(&mut crate::editor::tests::test_fixture::print_event);
            },
            |root| {
                let user = root.join("user");
                for name in ["gb_char.dbin", "gbk_char.dbin", "opengram.dbin"] {
                    let final_path = user.join(name);
                    let staged = user.join(format!("{name}.tmp"));
                    if law == DictionaryLaw::Pinyin {
                        assert!(staged.is_file(), "{name} was staged");
                        assert!(!final_path.exists(), "{name} was not renamed");
                    } else {
                        assert!(final_path.is_file(), "{name} was renamed");
                        assert!(!staged.exists(), "{name} has no staging file");
                    }
                }
                assert!(!user.join("merged.dbin.tmp").exists());
                assert!(!user.join("merged.dbin").exists());
                assert!(!user.join("user_pinyin_index.bin.tmp").exists());
                assert!(!user.join("user_bigram.db.tmp").exists());
            },
        );
    }

    // 074a2219 pinyin.cpp:1228–1291 reloads each library before merging its log.
    #[test]
    fn mask_out_returns_the_fault_at_the_library_reload() {
        fn under<F: crate::editor::flavor::Flavor>() {
            let law = F::DICTIONARY_LAW;
            let system = private_system("mask");
            let user = scratch("mask-user");
            let reaches = reaches_the_assert(&system);
            let mut context = crate::editor::tests::test_fixture::open_with::<F>(
                &system,
                Some(&user),
                PINYIN_DEFAULT_OPTION_WORD,
            )
            .expect("open");
            make_directory(&system, "merged.bin");
            let outcome = crate::util::tests::pin_site_of(|| {
                context.mask_out(
                    0xff00_0000,
                    0x0400_0000,
                    &mut crate::editor::tests::test_fixture::print_event,
                )
            });
            if reaches {
                assert_eq!(outcome, Err("memory_chunk.h:493".to_owned()), "{law:?}");
            } else {
                assert_eq!(outcome, Ok(Ok(true)), "{law:?}");
            }
            drop(context);
            let _ = std::fs::remove_dir_all(&system);
            let _ = std::fs::remove_dir_all(&user);
        }
        under::<crate::editor::Pinyin>();
        under::<crate::editor::Zhuyin>();
    }
}

mod library_totals {
    //! The facade total that the model divides by, across the library
    //! transitions the context owns: `mask_out`, `unload_phrase_library` and
    //! the import iterator's close step (`end_import`).

    use std::path::{Path, PathBuf};

    use crate::editor::tests::test_fixture::fixture_dir;
    use crate::editor::{Context, PINYIN_DEFAULT_OPTION_WORD, Pinyin};

    const GBK: u8 = 2;

    /// A private system directory under `parent`: every fixture file copied in,
    /// so the test needs no symbolic-link privilege on any host.
    fn private_system(parent: &Path) -> PathBuf {
        let dir = parent.join("system");
        std::fs::create_dir_all(&dir).expect("private system dir");
        for entry in std::fs::read_dir(fixture_dir()).expect("fixture dir") {
            let entry = entry.expect("fixture entry");
            std::fs::copy(entry.path(), dir.join(entry.file_name())).expect("copy a fixture file");
        }
        dir
    }

    fn open(system: &Path, user: &Path) -> Context<Pinyin> {
        crate::editor::tests::test_fixture::open_with::<crate::editor::Pinyin>(
            system,
            Some(user),
            PINYIN_DEFAULT_OPTION_WORD,
        )
        .expect("open")
    }

    fn facade_total<F: crate::editor::flavor::Flavor>(context: &Context<F>) -> u64 {
        context.unigram_total()
    }

    /// A context on a private system under `scratch` whose `gbk_char.bin`
    /// (library 2) is a checksum-valid, in-bounds chunk that
    /// `SubPhraseIndex::load` refuses at its second separator
    /// (`phrase_index.cpp:355`). Its local total is T, the facade total of the
    /// other libraries, which the facade does not add (`:242-246`). Answers the
    /// context and T.
    fn layout_failed_gbk_context(scratch: &Path) -> (Context<Pinyin>, u64) {
        let system = private_system(scratch);
        let user = scratch.join("user");
        std::fs::create_dir(&user).expect("user directory");
        let library = system.join("gbk_char.bin");
        let write = |total: u32| {
            let mut payload = [0_u8; 32];
            for (at, value) in [(0, total), (4, 17), (8, 20), (12, 24)] {
                payload[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
            payload[16] = b'#';
            payload[19] = b'!';
            let chunk =
                crate::dictionary::data::chunk_format::build_memory_chunk(&payload).expect("frame");
            std::fs::write(&library, chunk).expect("write gbk_char.bin");
        };
        write(0);
        let total = facade_total(&open(&system, &user));
        assert!(total > 0, "the other libraries hold a total");
        write(u32::try_from(total).expect("a guint32 total"));
        let context = open(&system, &user);
        assert_eq!(
            facade_total(&context),
            total,
            "the refused library adds nothing"
        );
        (context, total)
    }

    // 074a2219 phrase_index.cpp:243–245 subtracts the compacted local total.
    #[test]
    fn an_unload_after_mask_out_takes_out_the_compacted_total() {
        let scratch = tempfile::tempdir().expect("scratch");
        let (mut context, _) = layout_failed_gbk_context(scratch.path());
        assert_eq!(
            context.mask_out(
                0xFFFF_FFFF,
                0,
                &mut crate::editor::tests::test_fixture::print_event
            ),
            Ok(true)
        );
        assert!(context.unload_phrase_library(GBK));
        assert_eq!(facade_total(&context), 0);
    }
}

mod native {

    use crate::editor::import::ImportPlan;
    use crate::editor::tests::test_fixture::{native_fixture::*, *};
    use crate::editor::{Context, Pinyin, SaveError};
    use crate::input::OptionBits;
    use std::path::Path;

    // 074a2219 pinyin.cpp:377–401 orders library and bigram attachment.
    #[cfg(feature = "bdb")]
    #[test]
    fn init_opens_each_system_db_before_its_user_db() {
        let names = [
            "pinyin_index.bin",
            "user_pinyin_index.bin",
            "phrase_index.bin",
            "user_phrase_index.bin",
            "bigram.db",
            "user_bigram.db",
        ];
        let Some((_scratch, user, run)) = child(
            "editor::context::tests::native::init_opens_each_system_db_before_its_user_db",
            |user| {
                let system = private_system(user.parent().unwrap());
                write_user_conf(user, &system);
                for name in names {
                    let path = if name.starts_with("user_") {
                        user
                    } else {
                        &system
                    }
                    .join(name);
                    if path.exists() {
                        std::fs::remove_file(&path).unwrap();
                    }
                    std::fs::write(path, b"invalid DB").unwrap();
                }
                native_context::<crate::editor::Pinyin>(&system, user);
                native_context::<crate::editor::Zhuyin>(&system, user);
            },
        ) else {
            return;
        };
        let system = user.parent().unwrap().join("system");
        let paths = names.map(|name| {
            (if name.starts_with("user_") {
                &user
            } else {
                &system
            })
            .join(name)
        });
        let stderr = String::from_utf8_lossy(&run.stderr);
        let observed: Vec<_> = stderr
            .lines()
            .filter_map(|line| {
                paths
                    .iter()
                    .position(|path| line.contains(path.to_str().unwrap()))
            })
            .collect();
        assert_eq!(observed, [0, 1, 2, 3, 4, 5].repeat(2), "{stderr}");
    }

    // Register row 76 preserves the missing-library diagnostic and continuation.
    #[test]
    fn init_reports_an_absent_library_and_succeeds() {
        let Some((_scratch, user, run)) = child(
            "editor::context::tests::native::init_reports_an_absent_library_and_succeeds",
            |user| {
                let system = private_system(user.parent().unwrap());
                std::fs::remove_file(system.join("merged.bin")).unwrap();
                native_context::<crate::editor::Pinyin>(&system, user);
            },
        ) else {
            return;
        };
        let line =
            crate::editor::tests::test_fixture::event_line(crate::editor::Event::MapFailed {
                path: &user.parent().unwrap().join("system").join("merged.bin"),
            });
        assert!(String::from_utf8_lossy(&run.stderr).contains(&line));
    }

    // Rust contract: explicit reload maps the system chunk once.
    #[test]
    fn an_explicit_system_library_reload_opens_the_chunk_once() {
        use crate::dictionary::io::chunk::CHUNK_OPENS;
        // Library 2 is GBK, which both flavours unload. Library 1 is TSI to libzhuyin
        // and not GBK to libpinyin: neither unloads it (`zhuyin.cpp:383-385`,
        // `pinyin.cpp:468-470`).
        const TSI: u8 = 1;
        const GBK: u8 = 2;
        fn under<F: crate::editor::flavor::Flavor>(
            unload: fn(&mut crate::editor::Context<F>, u8) -> bool,
        ) {
            let law = F::DICTIONARY_LAW;
            let mut context = crate::editor::tests::test_fixture::open_with::<F>(
                &system_dir(),
                None,
                super::WORD,
            )
            .unwrap();
            assert!(!unload(&mut context, TSI), "{law:?}");
            assert!(context.runtime.dict().library_visible(TSI), "{law:?}");
            assert!(unload(&mut context, GBK));
            CHUNK_OPENS.set(0);
            assert!(
                context
                    .load_phrase_library(GBK, &mut crate::editor::tests::test_fixture::print_event)
            );
            assert_eq!(CHUNK_OPENS.get(), 1, "{law:?}");
            assert!(
                !context
                    .load_phrase_library(GBK, &mut crate::editor::tests::test_fixture::print_event)
            );
            assert_eq!(CHUNK_OPENS.get(), 1, "{law:?}");
        }
        under(crate::editor::Context::<crate::editor::Pinyin>::unload_phrase_library);
        under(crate::editor::Context::<crate::editor::Zhuyin>::unload_phrase_library);
    }

    // Register row 76 preserves the empty-library reload result.
    #[test]
    fn reload_of_an_empty_library_reports_and_answers_true() {
        let Some((_scratch, user, run)) = child(
            "editor::context::tests::native::reload_of_an_empty_library_reports_and_answers_true",
            |user| {
                let system = private_system(user.parent().unwrap());
                let mut context = native_context::<crate::editor::Pinyin>(&system, user);
                assert!(context.unload_phrase_library(2));
                let library = system.join("gbk_char.bin");
                std::fs::remove_file(&library).unwrap();
                std::fs::write(&library, b"").unwrap();
                assert!(
                    context.load_phrase_library(
                        2,
                        &mut crate::editor::tests::test_fixture::print_event
                    )
                );
            },
        ) else {
            return;
        };
        let line =
            crate::editor::tests::test_fixture::event_line(crate::editor::Event::MapFailed {
                path: &user.parent().unwrap().join("system").join("gbk_char.bin"),
            });
        assert!(String::from_utf8_lossy(&run.stderr).contains(&line));
    }

    // Rust contract: init updates the open counter before the source-copy failure.
    #[cfg(any(feature = "tkrzw", feature = "bdb"))]
    #[test]
    fn init_aborts_at_source_copy_failure_after_the_open_counter() {
        crate::dictionary::store::tests::death_test::assert_aborts_in_tempdir(
            "editor::context::tests::native::init_aborts_at_source_copy_failure_after_the_open_counter",
            |scratch| {
                let user = scratch.join("user");
                std::fs::create_dir(&user).unwrap();
                plant_bigram(
                    &user,
                    &[
                        (0x0100_0001_u32.to_le_bytes().to_vec(), vec![0; 4]),
                        (0x0100_0002_u32.to_le_bytes().to_vec(), vec![0; 4]),
                    ],
                );
            },
            |scratch| {
                let user = scratch.join("user");
                crate::dictionary::store::fail_source_read_after(1);
                let _ = crate::editor::tests::test_fixture::open_with::<crate::editor::Pinyin>(
                    &system_dir(),
                    Some(&user),
                    crate::editor::PINYIN_DEFAULT_OPTION_WORD,
                );
            },
            |scratch| {
                let marker = crate::dictionary::data::user_files::UserTableInfo::load_path(
                    &scratch.join("user/user.conf"),
                )
                .expect("marker after abort");
                assert_eq!(
                    marker.open_counter, 2,
                    "the init raised 1 to 2 before copying"
                );
            },
        );
    }

    // Rust contract: init stops when the user index copy fails.
    #[cfg(any(feature = "tkrzw", feature = "bdb"))]
    #[test]
    fn init_aborts_at_user_index_copy_failure() {
        crate::dictionary::store::tests::death_test::assert_aborts_in_tempdir(
            "editor::context::tests::native::init_aborts_at_user_index_copy_failure",
            |scratch| {
                let user = scratch.join("user");
                std::fs::create_dir(&user).unwrap();
                set_phrase_table_row(&user, "你好", &[0x0100_0001]);
                set_phrase_table_row(&user, "再见", &[0x0100_0002]);
            },
            |scratch| {
                let user = scratch.join("user");
                crate::dictionary::store::fail_source_read_after(1);
                let _ = crate::editor::tests::test_fixture::open_with::<crate::editor::Pinyin>(
                    &system_dir(),
                    Some(&user),
                    crate::editor::PINYIN_DEFAULT_OPTION_WORD,
                );
            },
            |scratch| {
                let marker = crate::dictionary::data::user_files::UserTableInfo::load_path(
                    &scratch.join("user/user.conf"),
                )
                .expect("marker after abort");
                assert_eq!(
                    marker.open_counter, 2,
                    "the init raised 1 to 2 before copying"
                );
            },
        );
    }

    /// The same failed second separator as phrase_index.cpp:355; its local
    /// total T is not added at load, but an unload subtracts it (:261-269).
    fn layout_failed_gbk_context(scratch: &Path) -> (Context<Pinyin>, u64) {
        let system = private_system(scratch);
        let user = scratch.join("user");
        std::fs::create_dir(&user).unwrap();
        let library = system.join("gbk_char.bin");
        let write = |total: u32| {
            let mut payload = [0_u8; 32];
            for (at, value) in [(0, total), (4, 17), (8, 20), (12, 24)] {
                payload[at..at + 4].copy_from_slice(&value.to_le_bytes());
            }
            payload[16] = b'#';
            payload[19] = b'!';
            std::fs::remove_file(&library).unwrap();
            std::fs::write(
                &library,
                crate::dictionary::data::chunk_format::build_memory_chunk(&payload).unwrap(),
            )
            .unwrap();
        };
        write(0);
        let mut context = native_context::<crate::editor::Pinyin>(&system, &user);
        let total = context.runtime.lm().amplified_total();
        context.finish();
        drop(context);
        assert!(total > 0);
        write(u32::try_from(total).unwrap());
        let context = native_context::<crate::editor::Pinyin>(&system, &user);
        assert_eq!(context.runtime.lm().amplified_total(), total);
        (context, total)
    }

    // 074a2219 phrase_index.cpp:651–652 skips an absent sub-index at end-import.
    #[test]
    fn an_import_that_ends_after_the_unload_keeps_the_zero_total() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut context, _) = layout_failed_gbk_context(scratch.path());
        assert!(context.unload_phrase_library(2));
        assert_eq!(context.runtime.lm().amplified_total(), 0);
        context.end_import();
        assert_eq!(context.runtime.lm().amplified_total(), 0);
    }

    // 074a2219 pinyin.cpp:655–660 compacts before a subsequent unload.
    #[test]
    fn an_unload_after_the_import_ends_keeps_the_facade_total() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut context, total) = layout_failed_gbk_context(scratch.path());
        context.end_import();
        assert!(context.unload_phrase_library(2));
        assert_eq!(context.runtime.lm().amplified_total(), total);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context
                .bind_instance(&mut instance)
                .parse_full_more("nihao"),
            Ok(5)
        );
        assert!(!native_window(&context, &mut instance, 0).is_empty());
    }

    // Rust contract: a failed-layout import uses the item sum for the next increment.
    #[test]
    fn an_increment_after_an_import_into_a_failed_layout_sees_the_item_sum() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut context, _) = layout_failed_gbk_context(scratch.path());
        assert_eq!(
            import_native(&mut context, 2, &[("龘龘", "da2'da2", 9)]),
            [true]
        );
        let token = tokens(&context, "龘龘")
            .into_iter()
            .find(|token| token >> 24 == 2)
            .unwrap();
        assert!(
            context
                .user_store_mut()
                .add_system_unigram_frequency(token, u32::MAX - 27)
        );
    }

    // Rust contract: save journals the imported item sum against the failed layout.
    #[test]
    fn a_save_after_an_import_into_a_failed_layout_journals_the_item_sum() {
        let scratch = tempfile::tempdir().unwrap();
        let (mut context, total) = layout_failed_gbk_context(scratch.path());
        assert_eq!(
            import_native(&mut context, 2, &[("龘龘", "da2'da2", 9)]),
            [true]
        );
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Ok(())
        );
        assert!(context.unload_phrase_library(2));
        assert_eq!(context.runtime.lm().amplified_total(), total);
        context.finish();
        let journal = std::fs::read(scratch.path().join("user/gbk_char.dbin")).unwrap();
        let word = |at: usize| u32::from_le_bytes(journal[8 + at..12 + at].try_into().unwrap());
        assert_eq!((word(0), word(4)), (4, 0));
        assert_eq!((u64::from(word(10)), word(14)), (total, 27));
    }

    fn two_headers() -> Vec<u8> {
        [modify_header(0, 1, 1), modify_header(0, 1, 2)].concat()
    }

    // 074a2219 pinyin.cpp:1260–1294 replays earlier journals before a later header stop.
    #[cfg(unix)]
    #[test]
    fn mask_out_replays_the_saved_library_before_a_later_log_header_stop() {
        let token = 0x0100_1225;
        let user = TempUserDir::new("mask-log-header");
        write_user_conf(&user.path, &system_dir());
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        let original = unigram(&context, token).unwrap();
        assert!(
            context
                .user_store_mut()
                .add_system_unigram_frequency(token, 7)
        );
        context.runtime.user_store_mut().mark_modified();
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Ok(())
        );
        assert!(
            context
                .user_store_mut()
                .add_system_unigram_frequency(token, 11)
        );
        assert_eq!(unigram(&context, token), Some(original + 18));

        let header_stop = directory_library(&user.path, "gbk_char.dbin");
        if header_stop {
            std::fs::write(
                user.path.join("opengram.dbin"),
                crate::dictionary::data::chunk_format::build_memory_chunk(&two_headers()).unwrap(),
            )
            .unwrap();
        }
        let before = files_of(&user.path);
        let result = crate::util::tests::pin_site_of(|| {
            context.mask_out(
                0x0100_0001,
                0x0100_0000,
                &mut crate::editor::tests::test_fixture::print_event,
            )
        });
        assert_eq!(
            result,
            if header_stop {
                Err("memory_chunk.h:493".to_owned())
            } else {
                Ok(Ok(true))
            }
        );
        assert_eq!(unigram(&context, token), Some(original + 7));
        assert_eq!(files_of(&user.path), before);
    }

    // 074a2219 pinyin.cpp:1250–1251 skips unloaded libraries during mask-out.
    #[test]
    fn mask_out_skips_the_log_of_an_unloaded_library() {
        let user = TempUserDir::new("mask-unloaded-log");
        write_user_conf(&user.path, &system_dir());
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        std::fs::write(
            user.path.join("gbk_char.dbin"),
            crate::dictionary::data::chunk_format::build_memory_chunk(&two_headers()).unwrap(),
        )
        .unwrap();
        assert!(context.unload_phrase_library(2));
        assert_eq!(
            context.mask_out(0, 0, &mut crate::editor::tests::test_fixture::print_event),
            Ok(true)
        );
    }

    // Register row 76 retains the mmap diagnostic and prevents partial masking.
    #[test]
    fn mask_out_over_an_unmappable_library_changes_nothing() {
        let Some((_scratch, user, run)) = child(
            "editor::context::tests::native::mask_out_over_an_unmappable_library_changes_nothing",
            |user| {
                write_user_conf(user, &system_dir());
                let system = private_system(user.parent().unwrap());
                let mut context = native_context::<crate::editor::Pinyin>(&system, user);
                assert_eq!(
                    import_native(&mut context, 1, &[("龘龘", "da2'da2", 1)]),
                    [true]
                );
                assert_eq!(
                    context.save_user(&mut crate::editor::tests::test_fixture::print_event),
                    Ok(())
                );
                assert_eq!(
                    import_native(&mut context, 7, &[("龘龘龘", "da2'da2'da2", 1)]),
                    [true]
                );
                assert!(
                    context
                        .user_store_mut()
                        .add_system_unigram_frequency(0x0100_1225, 7)
                );
                let items = [tokens(&context, "龘龘"), tokens(&context, "龘龘龘")];
                let count = unigram(&context, 0x0100_1225);
                let files = files_of(user);
                let library = system.join("gb_char.bin");
                let original = std::fs::read(&library).unwrap();
                std::fs::remove_file(&library).unwrap();
                assert_eq!(
                    context.mask_out(0, 0, &mut crate::editor::tests::test_fixture::print_event),
                    Ok(true)
                );
                assert_eq!(files_of(user), files);
                assert_eq!(unigram(&context, 0x0100_1225), count);
                assert_eq!(
                    [tokens(&context, "龘龘"), tokens(&context, "龘龘龘")],
                    items
                );
                std::fs::write(&library, original).unwrap();
                assert_eq!(
                    context.save_user(&mut crate::editor::tests::test_fixture::print_event),
                    Ok(())
                );
            },
        ) else {
            return;
        };
        assert_eq!(
            String::from_utf8_lossy(&run.stderr),
            crate::editor::tests::test_fixture::event_line(crate::editor::Event::MapFailed {
                path: &user.parent().unwrap().join("system").join("gb_char.bin"),
            })
        );
    }

    // Rust contract: the next armed save writes the masked user gram.
    #[test]
    fn a_masked_user_gram_leaves_the_file_at_the_next_armed_save() {
        let user = TempUserDir::new("issue677");
        let key = 0x0700_0001_u32.to_le_bytes().to_vec();
        let gram = gram_bytes(100, &[(0x0100_0001, 100)]);
        plant_bigram(&user.path, &[(key.clone(), gram.clone())]);
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        let stored = || {
            store_rows(&user.path.join("user_bigram.db"), true)
                .into_iter()
                .find(|(found, _)| *found == key)
                .map(|(_, value)| value)
        };
        assert_eq!(
            import_native(&mut context, 7, &[("达达", "da2'da2", 100)]),
            [true]
        );
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Ok(())
        );
        assert_eq!(
            context.mask_out(
                0x0f00_0000,
                0x0700_0000,
                &mut crate::editor::tests::test_fixture::print_event
            ),
            Ok(true)
        );
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Err(SaveError::NotModified)
        );
        assert_eq!(stored(), Some(gram));
        assert_eq!(
            import_native(&mut context, 7, &[("你你", "ni3'ni3", 100)]),
            [true]
        );
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Ok(())
        );
        assert_eq!(stored(), None);
    }

    // Rust contract: new instances read the context options.
    #[test]
    fn set_options_before_alloc_controls_incomplete_parse_length() {
        let mut context = open_context(crate::editor::PINYIN_DEFAULT_OPTION_WORD);
        context.set_options(OptionBits::empty());
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("nih"),
            Ok(2)
        );
        assert_eq!(
            native_window(&context, &mut instance, 0)
                .first()
                .unwrap()
                .text()
                .as_str(),
            Some("你")
        );
    }

    // Rust contract: set_options updates live parser settings.
    #[test]
    fn set_options_remasks_a_live_instance() {
        let mut context = open_context(crate::editor::PINYIN_DEFAULT_OPTION_WORD);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("nih"),
            Ok(2)
        );
        context.set_options(OptionBits::empty());
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("nih"),
            Ok(2)
        );
        assert_eq!(
            native_window(&context, &mut instance, 0)
                .first()
                .unwrap()
                .text()
                .as_str(),
            Some("你")
        );
        context.set_options(OptionBits::PINYIN_INCOMPLETE);
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("nih"),
            Ok(3)
        );
    }

    // Rust contract: the Hanyu parser receives the current tone bits.
    #[test]
    fn set_options_use_tone_reaches_the_hanyu_parser() {
        let mut context = open_context(crate::editor::PINYIN_DEFAULT_OPTION_WORD);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        context.set_options(OptionBits::PINYIN_INCOMPLETE);
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("zai4"),
            Ok(3)
        );
        context.set_options(OptionBits::PINYIN_INCOMPLETE | OptionBits::USE_TONE);
        for (input, consumed) in [("zai4", 4), ("zhuang4", 7), ("zai6", 3)] {
            assert_eq!(
                context.bind_instance(&mut instance).parse_full_more(input),
                Ok(consumed)
            );
        }
    }

    fn gbk_token<F: crate::editor::flavor::Flavor>(context: &Context<F>) -> u32 {
        let mut instance = crate::editor::Instance::<F>::default();
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("ni"),
            Ok(2)
        );
        native_window(context, &mut instance, 0)
            .iter()
            .filter_map(|row| row.token())
            .find(|token| token >> 24 == 2)
            .unwrap()
    }

    // Rust contract: a failed reload leaves its library unloaded.
    #[test]
    fn a_failed_reload_keeps_the_library_unloaded_until_the_next_load() {
        let scratch = tempfile::tempdir().unwrap();
        let system = private_system(scratch.path());
        let user = scratch.path().join("user");
        std::fs::create_dir(&user).unwrap();
        let mut context = native_context::<crate::editor::Pinyin>(&system, &user);
        let gbk = gbk_token(&context);
        assert!(context.unload_phrase_library(2));
        let library = system.join("gbk_char.bin");
        std::fs::remove_file(&library).unwrap();
        assert!(
            context.load_phrase_library(2, &mut crate::editor::tests::test_fixture::print_event)
        );
        assert!(
            !context
                .user_store_mut()
                .add_system_unigram_frequency(gbk, 1)
        );
        link_file(&system_dir().join("gbk_char.bin"), &library);
        assert!(
            context.load_phrase_library(2, &mut crate::editor::tests::test_fixture::print_event)
        );
        assert!(
            context
                .user_store_mut()
                .add_system_unigram_frequency(gbk, 1)
        );
    }

    // Rust contract: an unloaded library refuses writes until explicitly loaded.
    #[test]
    fn an_increment_and_an_import_into_an_unloaded_library_answer_false() {
        let user = TempUserDir::new("guards-unloaded");
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        let gbk = gbk_token(&context);
        assert!(context.unload_phrase_library(2));
        let total = context.runtime.lm().amplified_total();
        assert!(
            !context
                .user_store_mut()
                .add_system_unigram_frequency(gbk, 1)
        );
        let ImportPlan::Add {
            phrase,
            keys,
            original,
        } = plan(&context, 2, "单", "dan")
        else {
            panic!("planning precedes the unloaded-library guard")
        };
        assert!(
            context
                .user_store_mut()
                .add_system_phrase_in(2, original, &phrase, &keys, None)
                .is_err()
        );
        assert_eq!(context.runtime.lm().amplified_total(), total);
        context.end_import();
        assert!(
            context.load_phrase_library(2, &mut crate::editor::tests::test_fixture::print_event)
        );
        assert!(
            context
                .user_store_mut()
                .add_system_unigram_frequency(gbk, 1)
        );
    }

    // Rust contract: removing a saved phrase alone leaves a clean context unarmed.
    #[test]
    fn removing_the_last_saved_phrase_from_a_clean_context_does_not_persist() {
        let user = TempUserDir::new("clean-last-removal");
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        assert_eq!(
            import_native(&mut context, 7, &[("测侧", "ce'ce", 7)]),
            [true]
        );
        let saved = export_native(&context, 7);
        assert_eq!(saved.len(), 1);
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Ok(())
        );
        context.finish();
        drop(context);
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        let mut instance = crate::editor::Instance::<crate::editor::Pinyin>::default();
        assert_eq!(
            context.bind_instance(&mut instance).parse_full_more("cece"),
            Ok(4)
        );
        let window = native_window(&context, &mut instance, 0);
        let token = window
            .iter()
            .filter_map(|row| row.token())
            .find(|token| token >> 24 == 7)
            .unwrap();
        assert!(
            context
                .runtime
                .user_store_mut()
                .remove_user_phrase(token)
                .unwrap()
        );
        assert!(export_native(&context, 7).is_empty());
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Err(SaveError::NotModified)
        );
        context.finish();
        drop(context);
        let context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        assert_eq!(export_native(&context, 7), saved);
    }

    // 074a2219 pinyin.cpp:3734-3759: the removal asserts on a user token whose
    // item, phrase-table row or indexed reading is gone.
    #[test]
    #[should_panic(expected = "the pin asserts at pinyin.cpp:3743, :3750, :3759")]
    fn the_user_phrase_check_answers_the_removal_asserts() {
        use crate::editor::{Candidate, Instance, PinyinCandidateKind, PinyinInputMode};
        use crate::input::Column;
        let user = TempUserDir::new("user-phrase-check");
        let mut context = native_context::<Pinyin>(&system_dir(), &user.path);
        assert_eq!(
            import_native(&mut context, 7, &[("龘龘", "da2'da2", 5)]),
            [true]
        );
        let token = context
            .user_store()
            .token_for_phrase("龘龘")
            .unwrap()
            .unwrap();
        assert!(context.has_complete_user_phrase(token));
        let system = crate::dictionary::vocab::phrase_index_make_token(1, 1);
        assert!(!context.has_complete_user_phrase(system));
        let mut instance = Instance::<Pinyin>::default();
        let mut session = context.session(&mut instance);
        assert_eq!(session.parse(PinyinInputMode::FullPinyin, b"dada"), Ok(4));
        // Without the sentence row, which would take the text of the user row.
        assert!(
            session
                .guess_candidates(
                    Column::new(0),
                    crate::editor::SortOptions::WITHOUT_SENTENCE_CANDIDATE
                )
                .unwrap()
        );
        let key = session
            .candidates()
            .iter()
            .map(Candidate::key)
            .find(|key| key.token == Some(token))
            .expect("the user row");
        assert!(
            session
                .remove_user_candidate(key, PinyinCandidateKind::Normal)
                .is_ok()
        );
        assert!(!context.has_complete_user_phrase(token));
        let _ = context
            .session(&mut instance)
            .remove_user_candidate(key, PinyinCandidateKind::Normal);
    }

    // Rust contract: the next save persists a user unigram increment.
    #[test]
    fn user_unigram_increment_survives_a_later_save() {
        let user = TempUserDir::new("user-unigram-save");
        let mut context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        assert_eq!(
            import_native(&mut context, 7, &[("龘龘", "da2'da2", 5)]),
            [true]
        );
        let token = context
            .user_store()
            .token_for_phrase("龘龘")
            .unwrap()
            .unwrap();
        let base = unigram(&context, token).unwrap();
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Ok(())
        );
        assert_eq!(
            context
                .runtime
                .user_store_mut()
                .add_unigram_outcome(token, 9),
            crate::dictionary::user::UnigramAdd::Accepted
        );
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Err(SaveError::NotModified)
        );
        context.end_import();
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Ok(())
        );
        context.finish();
        drop(context);
        let context = native_context::<crate::editor::Pinyin>(&system_dir(), &user.path);
        assert_eq!(unigram(&context, token), Some(base + 9));
    }

    // Register row 123 refuses an oversized journal payload and retains modified state.
    #[test]
    fn oversized_journal_record_payloads_refuse_save_and_keep_modified() {
        use crate::dictionary::data::phrase_library::{ChunkItem, build_chunk};
        let system = TempSystemDir::new("oversized-journal-record");
        let user = TempUserDir::new("oversized-journal-record");
        let ni = crate::input::parser::PhoneticKey::from_pinyin("ni")
            .unwrap()
            .to_packed();
        let chunk = build_chunk(&[(
            1,
            &ChunkItem {
                phrase: vec![u32::from('你'); 128],
                unigram: 100,
                prons: vec![(vec![ni; 128], 1); 255],
            },
        )])
        .unwrap();
        std::fs::write(system.path.join("gb_char.bin"), chunk).unwrap();
        let mut context = native_context::<crate::editor::Pinyin>(&system.path, &user.path);
        let token = 0x0100_0001;
        assert_eq!(unigram(&context, token), Some(100));
        assert!(
            context
                .user_store_mut()
                .add_system_unigram_frequency(token, 1)
        );
        assert_eq!(unigram(&context, token), Some(101));
        context.end_import();
        assert!(context.runtime.user_store().is_modified());
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Err(SaveError::Store)
        );
        assert!(context.runtime.user_store().is_modified());
        assert!(!user.path.join("gb_char.dbin.tmp").exists());
        assert!(!user.path.join("gb_char.dbin").exists());
    }
}

mod native_files {
    use crate::dictionary::user::DictionaryLaw;
    use crate::editor::tests::test_fixture::{native_fixture::*, *};

    // Rust contract: unloading a user library hides its tokens.
    #[test]
    fn an_unloaded_user_library_hides_its_token_until_the_load() {
        let user = TempUserDir::new("token-unload");
        let mut context = native_context::<crate::editor::Zhuyin>(&system_dir(), &user.path);
        assert_eq!(
            import_native(&mut context, 7, &[("你好", "ㄋㄧˇ ㄏㄠˇ", 1)]),
            [true]
        );
        let found: Vec<_> = tokens(&context, "你好")
            .into_iter()
            .filter(|token| token >> 24 == 7)
            .collect();
        assert_eq!(found.len(), 1);
        let token = found[0];
        let shown = |context: &crate::editor::Context<crate::editor::Zhuyin>| {
            assert_eq!(
                context.runtime.dict().token_pronunciation_count(token),
                Some(1)
            );
            assert_eq!(
                context.runtime.dict().token_text(token),
                Some("你好".into())
            );
            let (length, keys) = context.runtime.dict().token_nth_keys(token, 0).unwrap();
            assert_eq!(length, 2);
            let bytes: Vec<u8> = keys
                .unwrap()
                .into_iter()
                .flat_map(u16::to_le_bytes)
                .collect();
            assert_eq!(bytes, [0x2b, 0x30, 0x86, 0x32]);
        };
        shown(&context);
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Ok(())
        );
        assert!(context.unload_phrase_library(7));
        assert_eq!(
            context.runtime.dict().token_pronunciation_count(token),
            None
        );
        assert_eq!(context.runtime.dict().token_text(token), None);
        assert_eq!(context.runtime.dict().token_nth_keys(token, 0), None);
        assert!(
            context.load_phrase_library(7, &mut crate::editor::tests::test_fixture::print_event)
        );
        shown(&context);
    }

    /// table_info.cpp:254-261 reads words across the newline; duplicate
    /// gbk_char.dbin destinations differ only in the two facades' rename law.
    fn short_row_session<F: crate::editor::flavor::Flavor>(user: &std::path::Path) {
        let law = F::DICTIONARY_LAW;
        let system = short_row_system(user.parent().unwrap());
        let mut context = native_context::<F>(&system, user);
        for text in if law == DictionaryLaw::Pinyin {
            ["nihao", "yishu"]
        } else {
            ["ni3hao3", "yi4shu4"]
        } {
            let mut instance = native_instance(&context);
            if law == DictionaryLaw::Pinyin {
                let _ = context.bind_instance(&mut instance).parse_full_more(text);
            } else {
                let _ = context
                    .bind_instance(&mut instance)
                    .parse_full_more_zhuyin(text);
            }
            guess(&context, &mut instance);
            let _sentence = sentence(&context, &instance, 0);
            assert!(
                native_window(&context, &mut instance, 0)
                    .iter()
                    .all(|row| row.token() != Some(0x0100_1225))
            );
        }
        let mut instance = native_instance(&context);
        let reading = if law == DictionaryLaw::Pinyin {
            let _ = context
                .bind_instance(&mut instance)
                .parse_full_more("nihao");
            "ce'shi'ci"
        } else {
            let _ = context
                .bind_instance(&mut instance)
                .parse_full_more_zhuyin("ni3hao3");
            "ㄘㄜˋ ㄕˋ ㄘˊ"
        };
        guess(&context, &mut instance);
        assert!(context.train(&instance, 0).unwrap());
        assert_eq!(
            import_native(&mut context, 7, &[("测试词", reading, 1)]),
            [true]
        );
        assert_eq!(
            context.save_user(&mut crate::editor::tests::test_fixture::print_event),
            Ok(())
        );
        context.finish();
        let mut sizes = files_of(user)
            .into_iter()
            .map(|(name, bytes)| (name, bytes.len()))
            .collect::<std::collections::BTreeMap<_, _>>();
        sizes.remove("user.conf");
        assert_eq!(
            sizes.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "addon.bin",
                "gbk_char.dbin",
                "merged.dbin",
                "network.bin",
                "opengram.dbin",
                "user.bin",
                "user_bigram.db",
                "user_phrase_index.bin",
                "user_pinyin_index.bin"
            ]
        );
        for (name, size) in [
            ("addon.bin", 27),
            ("gbk_char.dbin", 26),
            ("merged.dbin", 26),
            ("network.bin", 27),
            ("opengram.dbin", 26),
            ("user.bin", 71),
        ] {
            assert_eq!(sizes[name], size, "{name}");
        }
        let marker = std::fs::read_to_string(user.join("user.conf")).unwrap();
        let nl = super::TEXT_NEWLINE;
        assert!(
            marker.starts_with(&format!(
                "binary format version:7{nl}model data version:14{nl}"
            )) && marker.ends_with(&format!("{nl}open counter:0{nl}")),
            "{marker}"
        );
    }

    // 074a2219 table_info.cpp:254–261 scans across the newline; each save law emits its own diagnostics.
    #[rstest::rstest]
    #[case::pinyin(DictionaryLaw::Pinyin, "case_1_pinyin")]
    #[case::zhuyin(DictionaryLaw::Zhuyin, "case_2_zhuyin")]
    fn short_row_merged(#[case] law: DictionaryLaw, #[case] case: &str) {
        match law {
            DictionaryLaw::Pinyin => short_row_merged_under::<crate::editor::Pinyin>(case),
            DictionaryLaw::Zhuyin => short_row_merged_under::<crate::editor::Zhuyin>(case),
        }
    }

    fn short_row_merged_under<F: crate::editor::flavor::Flavor>(case: &str) {
        let law = F::DICTIONARY_LAW;
        let name = format!("editor::context::tests::native_files::short_row_merged::{case}");
        let Some((_scratch, user, run)) = child(&name, |user| match law {
            DictionaryLaw::Pinyin => short_row_session::<crate::editor::Pinyin>(user),
            DictionaryLaw::Zhuyin => short_row_session::<crate::editor::Zhuyin>(user),
        }) else {
            return;
        };
        let sep = std::path::MAIN_SEPARATOR;
        let dir = user.clone();
        let user = user.display();
        let mut expected = format!("open {user}{sep}user.conf failed.");
        if law == DictionaryLaw::Pinyin {
            expected.push_str(&crate::editor::tests::test_fixture::event_line(
                crate::editor::Event::RenameFailed {
                    from: &dir.join("gbk_char.dbin.tmp"),
                    to: &dir.join("gbk_char.dbin"),
                },
            ));
        }
        assert_eq!(String::from_utf8_lossy(&run.stderr), expected);
    }

    // Rust contract: save uses an empty baseline after the chunk layout fails.
    #[cfg(feature = "tkrzw")]
    #[test]
    fn a_save_over_a_failed_layout_journals_against_an_empty_index() {
        let Some((_scratch, user, _run)) = child(
            "editor::context::tests::native_files::a_save_over_a_failed_layout_journals_against_an_empty_index",
            |user| {
                let system = user.parent().unwrap().join("system");
                std::fs::create_dir(&system).unwrap();
                for entry in std::fs::read_dir(contract_data::contract_data_dir()).unwrap() {
                    let entry = entry.unwrap();
                    if entry.file_type().unwrap().is_file() {
                        link_file(&entry.path(), &system.join(entry.file_name()));
                    }
                }
                let mut context = native_context::<crate::editor::Pinyin>(&system, user);
                train_once(&mut context);
                replace_with_failed_layout(&system.join("merged.bin"), 123);
                assert_eq!(
                    context.save_user(&mut crate::editor::tests::test_fixture::print_event),
                    Ok(())
                );
            },
        ) else {
            return;
        };
        let journal = std::fs::read(user.join("merged.dbin")).unwrap();
        assert_eq!(journal.len(), 38_252);
        use sha2::Digest as _;
        assert_eq!(
            sha2::Sha256::digest(&journal)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
            "59eed2f9ef43edc1f6e62b72a6f83c6ac2b83e4a56f9956a19c0452dce92a34a"
        );
        assert_eq!(journal_walk(&journal), (Some((123, 1001)), [1, 1001, 0, 0]));
    }

    #[cfg(feature = "tkrzw")]
    fn journal_walk(data: &[u8]) -> (Option<(u32, u32)>, [u32; 4]) {
        let payload = &data[8..];
        let word = |at: usize| u32::from_le_bytes(payload[at..at + 4].try_into().expect("a word"));
        let half = |at: usize| usize::from(u16::from_le_bytes([payload[at], payload[at + 1]]));
        let (mut at, mut header, mut counts) = (0, None, [0; 4]);
        while at + 10 <= payload.len() {
            match word(at) {
                4 => {
                    header.get_or_insert((word(at + 10), word(at + 14)));
                    counts[0] += 1;
                    at += 10 + 2 * half(at + 8);
                }
                kind @ (1 | 2) => {
                    counts[kind as usize] += 1;
                    at += 10 + half(at + 8);
                }
                3 => {
                    counts[3] += 1;
                    at += 12 + half(at + 8) + half(at + 10);
                }
                _ => break,
            }
        }
        (header, counts)
    }
}

/// Every default-library token the LONGER path can reach, with the extra
/// tokens a test added: where the dictionary answers an item unigram, it is
/// the model's `unigram_freq`. Returns how many tokens carried one, and
/// how many the model answered instead.
fn check_item_unigrams<F: crate::editor::flavor::Flavor>(
    ctx: &Context<F>,
    extra: &[u32],
) -> (usize, usize) {
    use crate::dictionary::model::{Dictionary, LanguageModel};
    let dict = ctx.runtime.dict();
    let lm = ctx.runtime.lm();
    let mut tokens = extra.to_vec();
    for library in 1..16_u8 {
        let base = crate::dictionary::vocab::phrase_index_make_token(library, 0);
        if let Some(chunk) = dict.system().libraries().library(base) {
            tokens.extend(
                chunk
                    .token_range()
                    .map(|slot| crate::dictionary::vocab::phrase_index_make_token(library, slot)),
            );
        }
    }
    let (mut item, mut model) = (0, 0);
    for token in tokens {
        match dict.phrase_length_and_item_unigram(token, usize::MAX) {
            Some((_, Some(unigram))) => {
                let expected = lm.unigram_freq(&token);
                assert_eq!(Some(u64::from(unigram)), expected, "token {token:#010x}");
                item += 1;
            }
            Some((_, None)) => model += 1,
            None => {}
        }
    }
    (item, model)
}

// 074a2219 pinyin.cpp:1899-1911 reads the LONGER unigram from the item it
// fetched; the dictionary answers that field only where it is the model's.
#[test]
fn the_longer_item_unigram_is_the_models_in_every_session_state() {
    const USER: u8 = 7;
    let user = tempfile::tempdir().expect("user dir");
    let mut ctx = open(user.path());
    let (gbk, text) = first_item(&ctx, GBK);

    // A fresh profile: the shipped items.
    let (fresh, model) = check_item_unigrams(&ctx, &[]);
    assert!(fresh > 0);
    assert_eq!(model, 0, "every default library is covered");

    // A trained token: the live buffer's item.
    let before = check_item_unigrams(&ctx, &[]);
    assert!(
        ctx.runtime
            .user_store_mut()
            .add_system_unigram_frequency(gbk, 5)
    );
    assert_eq!(check_item_unigrams(&ctx, &[]), before);

    // A saved library unloaded and loaded again: the replayed log.
    import(&mut ctx, GBK, gbk, &text, 1);
    assert_eq!(
        ctx.save_user(&mut crate::editor::tests::test_fixture::print_event),
        Ok(())
    );
    assert!(ctx.unload_phrase_library(GBK));
    assert!(ctx.load_phrase_library(GBK, &mut crate::editor::tests::test_fixture::print_event));
    assert_eq!(check_item_unigrams(&ctx, &[]), before);

    // A user-library phrase: its own item, with no shipped chunk.
    let syllable = SyllableKey::from_text("a").expect("syllable").index();
    let keys = vec![toned_key(syllable, 1).expect("key"); text.char_count().expect("length")];
    let added = ctx
        .user_store_mut()
        .add_phrase_in(USER, &text, &keys, Some(3))
        .expect("user phrase");
    let (item, model) = check_item_unigrams(&ctx, &[added]);
    assert_eq!((item, model), (before.0 + 1, 0));
}

// The proof covers a library with an original; a system row that names no
// user file has none, so its tokens read the model.
#[test]
fn a_system_row_without_a_user_file_reads_the_model_unigram() {
    use crate::dictionary::model::Dictionary;
    let scratch = tempfile::tempdir().expect("scratch");
    let system = system_with_gbk_naming_no_user_file(scratch.path());
    // The pin refuses this row with a user directory (`NullUserFile`), so
    // the layout opens without one.
    let ctx =
        crate::editor::tests::test_fixture::open_with::<crate::editor::Pinyin>(&system, None, WORD)
            .expect("opens");
    let token = |library| crate::dictionary::vocab::phrase_index_make_token(library, 1);
    let dict = ctx.runtime.dict();
    assert!(matches!(
        dict.phrase_length_and_item_unigram(token(GBK), usize::MAX),
        Some((_, None))
    ));
    assert!(matches!(
        dict.phrase_length_and_item_unigram(token(GB), usize::MAX),
        Some((_, Some(_)))
    ));
    let (item, model) = check_item_unigrams(&ctx, &[]);
    assert!(item > 0 && model > 0);
}
