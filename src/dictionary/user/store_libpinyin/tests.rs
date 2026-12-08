use super::*;
use crate::dictionary::store::{DefaultStore, StoreError};
use crate::dictionary::user::SystemLibrary;
use crate::dictionary::user::seed_bigram;
use crate::dictionary::user::tests::test_session::tempdir;

/// The container's gram under `key`, owned: `None` on a miss.
fn gram(raw: &DefaultUserBigramDb, key: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
    let mut value = Vec::new();
    Ok(raw.get(key, &mut value)?.then_some(value))
}
use crate::dictionary::user::store::UserStore;
use crate::input::parser::PhoneticKey;

/// Basis: policy row 101 (`074a2219 phrase_large_table3.cpp:32-39,57-65,103-117`: each operation refuses first).
#[test]
fn a_partial_phrase_table_record_is_refused_before_any_change() {
    let keys = |text: &str| {
        packed_to_pinyin_keys(&[PhoneticKey::from_pinyin(text).unwrap().to_packed()]).unwrap()
    };
    let dir = tempdir("partial-phrase-record");
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .unwrap();
    store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"你".into(),
            &keys("ni"),
            Some(5),
        )
        .unwrap();
    {
        let target = store.session_target();
        let mut phrases = target.phrases_mut();
        let words: Vec<u32> = "他".chars().map(u32::from).collect();
        phrases
            .phrase_table
            .push_record(
                &crate::dictionary::user::phrase_key_ucs4(&words),
                &[1, 0, 0, 7, 9],
            )
            .unwrap();
    }
    let snapshot = |store: &UserStore| format!("{:?}", store.session_target().phrases());
    let before = snapshot(&store);
    let added = store.add_phrase_in(
        crate::dictionary::vocab::USER_DICTIONARY,
        &"他".into(),
        &keys("ta"),
        Some(5),
    );
    assert!(
        matches!(added, Err(UserStoreError::Persistence)),
        "{added:?}"
    );
    assert_eq!(snapshot(&store), before);
    // The merge into a shipped item checks the user record under the phrase too.
    let merged =
        store.add_system_phrase_in(1, Some(0x0100_0001), &"他".into(), &keys("ta"), Some(5));
    assert!(
        matches!(merged, Err(UserStoreError::Persistence)),
        "{merged:?}"
    );
    assert_eq!(snapshot(&store), before);
    let promoted = crate::dictionary::user::tests::test_session::promote(
        &mut store,
        "他",
        &[(keys("ta"), 5)],
        5,
    );
    assert!(
        matches!(promoted, Err(UserStoreError::Persistence)),
        "{promoted:?}"
    );
    assert_eq!(snapshot(&store), before);
    let masked = store.mask_out(0xffff_ffff, 0x0700_0001);
    assert!(
        matches!(masked, Err(UserStoreError::Persistence)),
        "{masked:?}"
    );
    assert_eq!(snapshot(&store), before);
}

fn profile_snapshot(dir: &std::path::Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            (
                entry.file_name().to_string_lossy().into_owned(),
                std::fs::read(entry.path()).unwrap_or_default(),
            )
        })
        .collect()
}

/// The files of a profile other than the staged `.tmp` ones.
fn settled(snapshot: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    snapshot
        .iter()
        .filter(|(name, _)| !name.ends_with(".tmp"))
        .map(|(name, bytes)| (name.clone(), bytes.clone()))
        .collect()
}

fn open_law(name: &str, law: DictionaryLaw) -> (PathBuf, UserStore) {
    let dir = tempdir(name);
    let store =
        crate::dictionary::user::tests::test_session::open(&dir, originals(), versions(), law)
            .unwrap();
    (dir, store)
}

/// Basis: policy row 112 (the user chunk copy stops the save where it is; a retry under the limit saves).
#[test]
fn a_user_chunk_copy_at_the_limit_stops_the_save_where_it_is() {
    use crate::dictionary::user::user_library::TestLimits;
    let keys = |text: &str| {
        packed_to_pinyin_keys(&[PhoneticKey::from_pinyin(text).unwrap().to_packed()]).unwrap()
    };
    for law in [DictionaryLaw::Pinyin, DictionaryLaw::Zhuyin] {
        let (dir, mut store) = open_law("save-limit-user", law);
        let first = store
            .add_phrase_in(
                crate::dictionary::vocab::USER_DICTIONARY,
                &"你".into(),
                &keys("ni"),
                Some(5),
            )
            .unwrap();
        store
            .add_phrase_in(
                crate::dictionary::vocab::USER_DICTIONARY,
                &"他".into(),
                &keys("ta"),
                Some(5),
            )
            .unwrap();
        store.mark_modified();
        let content = 8 + 2 * 16;
        let before = profile_snapshot(&dir);
        {
            let _limits = TestLimits::set(content);
            let result = store.save_reporting();
            assert!(
                matches!(result, Err(UserStoreError::SaveTooLarge)),
                "{law:?}: {result:?}"
            );
        }
        assert!(store.is_modified(), "the session stays dirty");
        let after = profile_snapshot(&dir);
        if law == DictionaryLaw::Pinyin {
            assert!(after.contains_key("gb_char.dbin.tmp"), "staged");
            assert_eq!(settled(&after), settled(&before), "no rename ran");
        } else {
            assert!(!after.contains_key("gb_char.dbin.tmp"));
            assert!(after.contains_key("gb_char.dbin"), "renamed at once");
        }
        let created: Vec<_> = after
            .keys()
            .filter(|name| !before.contains_key(*name))
            .cloned()
            .collect();
        let earlier = [
            "gb_char.dbin",
            "gbk_char.dbin",
            "opengram.dbin",
            "merged.dbin",
            "addon.bin",
            "network.bin",
        ];
        for name in &created {
            let stem = name.strip_suffix(".tmp").unwrap_or(name);
            assert!(
                earlier.contains(&stem),
                "{law:?}: later file {name} was touched"
            );
        }
        assert_eq!(after.get("user.conf"), before.get("user.conf"));
        assert!(store.remove_user_phrase(first).unwrap());
        {
            let _limits = TestLimits::set(content);
            store.mark_modified();
            store.save_reporting().unwrap();
        }
        assert!(!store.is_modified());
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

fn largest_journal(dir: &std::path::Path) -> u64 {
    profile_snapshot(dir)
        .iter()
        .filter(|(name, _)| name.ends_with(".dbin"))
        .map(|(_, bytes)| bytes.len() as u64 - 8)
        .max()
        .unwrap()
}

fn trained(name: &str, law: DictionaryLaw) -> (PathBuf, UserStore) {
    let (dir, mut store) = open_law(name, law);
    store.train_pronunciations(
        crate::dictionary::vocab::phrase_index_make_token(1, 1),
        &mut crate::dictionary::model::lent(std::iter::once(vec![PhoneticKey::new(23, 0, 1, 0)])),
        5,
    );
    store.mark_modified();
    (dir, store)
}

/// Basis: policy row 112 (the encoded journal is checked: J stops, J + 1 saves).
#[test]
fn a_system_journal_copy_at_the_limit_stops_the_save_and_retries() {
    use crate::dictionary::user::user_library::TestLimits;
    for law in [DictionaryLaw::Pinyin, DictionaryLaw::Zhuyin] {
        let (probe_dir, mut probe) = trained("save-limit-probe", law);
        probe.save_reporting().unwrap();
        let journal = largest_journal(&probe_dir);
        drop(probe);
        std::fs::remove_dir_all(probe_dir).unwrap();

        let (dir, mut store) = trained("save-limit-log", law);
        let marker = profile_snapshot(&dir).get("user.conf").cloned();
        {
            let _limits = TestLimits::set(journal);
            let result = store.save_reporting();
            assert!(
                matches!(result, Err(UserStoreError::SaveTooLarge)),
                "{law:?}: {result:?}"
            );
        }
        assert!(store.is_modified());
        assert_eq!(
            profile_snapshot(&dir).get("user.conf"),
            marker.as_ref(),
            "no marker was written"
        );
        {
            let _limits = TestLimits::set(journal + 1);
            store.save_reporting().unwrap();
        }
        assert!(!store.is_modified());
        assert_eq!(largest_journal(&dir), journal);
        // The u16 record-length refusal must beat the bulk-copy refusal,
        // even after the header and an earlier record exceeded that limit.
        let huge = ChunkItem {
            phrase: vec![0x4f60; 255],
            unigram: 1,
            prons: vec![(vec![0; 255], 1); 128],
        };
        store.seed_from_state(&UserState {
            system_overrides: crate::dictionary::user::LibraryTable::from([(
                1,
                BTreeMap::from([(3, Some(huge))]),
            )]),
            ..UserState::default()
        });
        store.mark_modified();
        let before_encoding = profile_snapshot(&dir);
        {
            let _limits = TestLimits::set(1);
            let result = store.save_reporting();
            assert!(
                matches!(result, Err(UserStoreError::Persistence)),
                "{law:?}: {result:?}"
            );
        }
        assert!(store.is_modified());
        assert_eq!(
            profile_snapshot(&dir),
            before_encoding,
            "encoding precedes file output"
        );
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// Basis: policy row 112 (the journal is checked against the baseline the save reports).
#[test]
fn the_actual_baseline_decides_the_journal_threshold() {
    use crate::dictionary::user::SaveBaseline;
    use crate::dictionary::user::user_library::TestLimits;
    let live = || {
        let mut library = originals().remove(&1).unwrap();
        let item = library.items.get_mut(&1).unwrap();
        item.prons[0].1 = 105;
        library
    };
    let sizes = |changed: bool| {
        let (dir, mut store) = trained("save-limit-baseline-probe", DictionaryLaw::Pinyin);
        store
            .save_reporting_with_baseline(
                &[],
                |nibble, _| match (changed, nibble) {
                    (true, 1) => SaveBaseline::Changed(live()),
                    _ => SaveBaseline::Keep,
                },
                &mut crate::dictionary::user::tests::test_session::print_rename_failed,
            )
            .unwrap();
        let size = largest_journal(&dir);
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
        size
    };
    let against_original = sizes(false);
    let against_disk = sizes(true);
    assert!(
        against_disk < against_original,
        "{against_disk} {against_original}"
    );

    let (dir, mut store) = trained("save-limit-baseline", DictionaryLaw::Pinyin);
    let _limits = TestLimits::set(against_original);
    store
        .save_reporting_with_baseline(
            &[],
            |nibble, _| match nibble {
                1 => SaveBaseline::Changed(live()),
                _ => SaveBaseline::Keep,
            },
            &mut crate::dictionary::user::tests::test_session::print_rename_failed,
        )
        .unwrap();
    assert!(!store.is_modified());
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Basis: `phrase_index.cpp:169-171,237-248` (the stored total of an empty chunk; overflow refused).
#[test]
fn the_first_import_into_an_empty_chunk_starts_from_its_stored_total() {
    use crate::dictionary::data::chunk_format::build_memory_chunk;
    use crate::dictionary::data::phrase_library::build_chunk;
    use crate::dictionary::data::user_files::read_chunk_payload;
    let dir = tempdir("empty-chunk-total");
    let mut first = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .unwrap();
    first.mark_modified();
    first.save_reporting().unwrap();
    drop(first);
    let mut payload = read_chunk_payload(&build_chunk(&[]).unwrap())
        .unwrap()
        .to_vec();
    payload[..4].copy_from_slice(&(u32::MAX - 20).to_le_bytes());
    std::fs::write(dir.join("user.bin"), build_memory_chunk(&payload).unwrap()).unwrap();
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .unwrap();
    let keys = |text: &str| {
        packed_to_pinyin_keys(&[PhoneticKey::from_pinyin(text).unwrap().to_packed()]).unwrap()
    };
    assert_eq!(
        crate::dictionary::user::tests::test_session::library_total(
            &store,
            crate::dictionary::vocab::USER_DICTIONARY
        ),
        u32::MAX - 20
    );
    let unigram = |store: &UserStore, token: u32| {
        store
            .session_target()
            .phrases()
            .item(token)
            .unwrap()
            .unigram()
    };
    let first = store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"你".into(),
            &keys("ni"),
            Some(5),
        )
        .unwrap();
    assert_eq!(unigram(&store, first), 15, "the first import is accepted");
    let second = store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"他".into(),
            &keys("ta"),
            Some(5),
        )
        .unwrap();
    assert_eq!(unigram(&store, second), 0, "the second overflows the total");
    assert_eq!(
        crate::dictionary::user::tests::test_session::library_total(
            &store,
            crate::dictionary::vocab::USER_DICTIONARY
        ),
        u32::MAX - 5
    );
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Basis: `pinyin.cpp:655-660,1139`, `phrase_index.cpp:208-235,648-675` (compaction points only).
#[test]
fn the_session_arena_compacts_only_at_the_pins_points() {
    let dir = tempdir("compaction-points");
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .unwrap();
    let keys =
        packed_to_pinyin_keys(&[PhoneticKey::from_pinyin("ni").unwrap().to_packed()]).unwrap();
    let length = |store: &UserStore| {
        store
            .session_target()
            .phrases()
            .libraries
            .get(&crate::dictionary::vocab::USER_DICTIONARY)
            .map_or(0, |library| library.content_len())
    };
    let token = store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"你".into(),
            &keys,
            Some(5),
        )
        .unwrap();
    let other = |text: &str| {
        packed_to_pinyin_keys(&[PhoneticKey::from_pinyin(text).unwrap().to_packed()]).unwrap()
    };
    let readings = ["a", "e", "ba", "bi", "da", "de", "fa", "fu"];
    for reading in readings {
        store
            .add_phrase_in(
                crate::dictionary::vocab::USER_DICTIONARY,
                &"你".into(),
                &other(reading),
                Some(0),
            )
            .unwrap();
    }
    let _ = token;
    let grown = length(&store);
    assert!(grown > 200, "dead bytes are not collected: {grown}");
    store.compact_libraries();
    let live = length(&store);
    assert_eq!(live, 8 + 6 + 4 + 9 * 6, "end-import compacts to the item");
    for reading in ["ga", "ge", "ha", "he", "ji", "ka", "ke", "la"] {
        store
            .add_phrase_in(
                crate::dictionary::vocab::USER_DICTIONARY,
                &"你".into(),
                &other(reading),
                Some(0),
            )
            .unwrap();
    }
    let grown = length(&store);
    assert!(grown > 2 * live);
    store.mark_modified();
    store.save_reporting().unwrap();
    assert_eq!(length(&store), 8 + 6 + 4 + 17 * 6, "save compacts");
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Basis: Rust contract (one arena owns each user item through writes, unload and load).
#[test]
fn session_phrases_have_one_arena_owner_through_writes_and_reload() {
    let dir = tempdir("arena-owner");
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .unwrap();
    let ni = PhoneticKey::from_pinyin("ni").unwrap();
    let keys = packed_to_pinyin_keys(&[ni.to_packed()]).unwrap();
    let token = store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"你".into(),
            &keys,
            Some(5),
        )
        .unwrap();
    store.train_pronunciations(
        token,
        &mut crate::dictionary::model::lent(std::iter::once(vec![ni])),
        7,
    );
    assert_eq!(store.phrase(token).unwrap().pronunciations()[0].count(), 12);
    store.mark_modified();
    store.save_reporting().unwrap();
    store.unload_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    assert!(store.phrase(token).is_none());
    store.load_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    assert_eq!(store.user_pronunciation_count(token), Some(1));
    assert_eq!(store.phrase(token).unwrap().pronunciations()[0].count(), 12);
    assert!(store.phrase_exists(token));
    assert_eq!(store.phrase_length(token), Some(1));
    let first = store
        .with_nth_pronunciation_words(token, 0, |_, words| words.map(<[u8]>::to_vec))
        .unwrap()
        .unwrap();
    let first: Vec<u16> = first
        .as_chunks::<2>()
        .0
        .iter()
        .map(|bytes| u16::from_le_bytes(*bytes))
        .collect();
    assert_eq!(packed_to_pinyin_keys(&first).unwrap(), keys);
    assert_eq!(
        store.with_nth_pronunciation_words(token, usize::MAX, |_, words| words.is_none()),
        Some(true)
    );
    assert!(store.remove_user_phrase(token).unwrap());
    assert!(store.phrase(token).is_none());
    assert!(!store.phrase_exists(token));
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Basis: `074a2219 phrase_index.cpp:33-50` (stored words are copied verbatim).
#[test]
fn foreign_stored_word_is_verbatim_through_the_arena_reader() {
    use crate::dictionary::data::phrase_library::build_chunk;
    use crate::dictionary::user::user_library::UserLibrary;

    let dir = tempdir("arena-foreign-word");
    let store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .unwrap();
    let item = ChunkItem {
        phrase: vec![0x4f60],
        unigram: 5,
        prons: vec![(vec![0x8000], 7)],
    };
    let library = UserLibrary::load(&build_chunk(&[(1, &item)]).unwrap()).unwrap();
    let target = store.session_target();
    let mut phrases = target.phrases_mut();
    phrases
        .libraries
        .insert(crate::dictionary::vocab::USER_DICTIONARY, library);
    drop(phrases);
    let token = crate::dictionary::vocab::phrase_index_make_token(
        crate::dictionary::vocab::USER_DICTIONARY,
        1,
    );
    let mut borrowed = None;
    assert!(
        store
            .with_nth_pronunciation_words(token, 0, |length, words| {
                borrowed = Some((length, words.map(<[u8]>::to_vec)));
            })
            .is_some()
    );
    assert_eq!(borrowed, Some((1, Some(vec![0x00, 0x80]))));
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

fn originals() -> SystemOriginals {
    let mut items = BTreeMap::new();
    items.insert(
        1_u32,
        ChunkItem {
            phrase: vec![0x4f60],
            unigram: 100,
            prons: vec![(vec![PhoneticKey::new(23, 0, 1, 0).to_packed()], 100)],
        },
    );
    crate::dictionary::user::LibraryTable::from([(
        1_u8,
        SystemLibrary {
            mapped: None,
            total: 100,
            range_end: 2,
            items,
        },
    )])
    .into()
}

fn versions() -> SystemVersions {
    SystemVersions::for_this_build(7, 14)
}

/// Basis: policy row 118 (`phrase_index.h:628-635`: no sub-index refuses the unigram; the bigram trains).
#[test]
fn unloaded_training_keeps_bigram_but_never_materializes_an_item() {
    {
        let dir = tempdir("unloaded-training");
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("session");
        let token = 0x0100_0001;
        store.reset_system_library(1);
        let before = store.unigram_total();
        assert!(!store.add_system_unigram_frequency(token, 7));
        assert_eq!(
            store.add_unigram_outcome(token, 483),
            crate::dictionary::user::UnigramAdd::Missing
        );
        assert_eq!(store.observe_selection(1, token).unwrap(), 69);
        store.train_pronunciations(
            token,
            &mut crate::dictionary::model::lent(std::iter::from_fn(|| {
                panic!("unloaded pronunciation step consumed a reading")
            })),
            69,
        );
        assert_eq!(store.unigram_total(), before);
        assert!(!store.has_system_items());
        assert_eq!(store.count_delta(Some(1), token).unwrap().bigram_count, 69);
        assert!(store.is_modified());
        store.load_system_libraries(originals());
        assert!(store.add_system_unigram_frequency(token, 7));
        assert_eq!(store.system_unigram(token), Some(107));
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// Basis: `phrase_index_logger.h:202` (the failed reload leaves the library without a sub-index).
#[test]
fn failed_system_reload_keeps_the_unloaded_guard() {
    use crate::dictionary::data::chunk_format::build_memory_chunk;
    use crate::dictionary::data::user_files::{LogRecord, encode_log_records};

    let dir = tempdir("unloaded-failed-reload");
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .unwrap();
    store.reset_system_library(1);
    let mut log = encode_log_records(&[LogRecord::ModifyHeader {
        old_total: 100,
        new_total: 100,
    }])
    .unwrap();
    log[4..8].copy_from_slice(&1_u32.to_le_bytes());
    std::fs::write(dir.join("gb_char.dbin"), build_memory_chunk(&log).unwrap()).unwrap();
    assert_eq!(
        crate::util::tests::pin_site_of(|| store.load_system_libraries(originals())),
        Err("phrase_index_logger.h:202".to_owned())
    );
    assert!(!store.add_system_unigram_frequency(0x0100_0001, 7));
    assert!(!store.has_system_items());
    std::fs::remove_file(dir.join("gb_char.dbin")).unwrap();
    store.load_system_libraries(originals());
    assert!(store.add_system_unigram_frequency(0x0100_0001, 7));
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Basis: `074a2219 phrase_index.cpp:237-248,345` (stored totals stay independent of item sums).
#[test]
fn user_library_and_add_views_seed_stored_totals() {
    use crate::dictionary::data::phrase_library::{build_chunk, encode_phrase_item};
    use crate::dictionary::data::user_files::LogRecord;
    use crate::dictionary::user::user_library::UserLibrary;

    let ni = PhoneticKey::from_pinyin("ni").unwrap().to_packed();
    let eng = PhoneticKey::from_pinyin("eng").unwrap().to_packed();
    let items = BTreeMap::from([
        (
            1,
            ChunkItem {
                phrase: vec![0x4f60],
                unigram: 11,
                prons: vec![
                    (vec![ni], 3),
                    (vec![eng], 7),
                    (vec![ni], 9),
                    (vec![0xffff], 1),
                ],
            },
        ),
        (
            1024,
            ChunkItem {
                phrase: vec![0x8000_0000, 0],
                unigram: 13,
                prons: vec![(vec![ni, ni], 13)],
            },
        ),
    ]);
    let added = ChunkItem {
        phrase: vec![0x597d],
        unigram: 17,
        prons: vec![(vec![ni | 0x8000], 5), (vec![ni], 12)],
    };
    let originals = originals();
    let libraries: crate::dictionary::user::LibraryTable<_> = [5, 7]
        .into_iter()
        .map(|nibble| {
            let file = build_chunk(
                &items
                    .iter()
                    .map(|(&slot, item)| (slot, item))
                    .collect::<Vec<_>>(),
            )
            .unwrap();
            (nibble, UserLibrary::load(&file).unwrap())
        })
        .collect();
    let mut merge = crate::dictionary::user::replay::Merge::new(originals.get(&1));
    assert!(
        merge
            .apply_fixture(&LogRecord::Add {
                token: 0x0100_0003,
                new_item: encode_phrase_item(&added).unwrap(),
            })
            .is_ok()
    );
    let mut skipped = Vec::new();
    let (_, owned, retained) = merge.finish_views(&mut Some(&mut skipped), &"test");
    assert!(
        owned.is_empty(),
        "ADD must remain a view until rows are seeded"
    );
    assert!(skipped.is_empty());
    let replayed = crate::dictionary::user::LibraryTable::from([(1, retained.unwrap())]);
    let totals = crate::dictionary::user::LibraryTable::from([(1, 117), (5, 1000), (7, 24)]);
    let seeded = seed_totals(&originals, &totals, &replayed, &libraries);
    assert_eq!(
        seeded.offsets,
        crate::dictionary::user::LibraryTable::from([(5, 976)])
    );
    assert_eq!(seeded.facade_extra, 1024);
    assert!(
        seeded.totals.is_empty(),
        "the replayed library retains its own total"
    );
}

/// Basis: `pinyin.cpp:2786-2798` (the count reads only the item header).
#[test]
fn header_only_count_survives_session_transfer() {
    use crate::dictionary::user::live_system::{LiveSystemItems, Lookup};
    let dir = tempdir("header-only-count");
    let path = dir.join("count.bin");
    let content = [vec![0; 8], vec![255, 17]].concat();
    let offsets = [0_u32, 8, 10, 0];
    let index_two = 17 + offsets.len() as u32 * 4 + 1;
    let mut payload = Vec::new();
    for value in [0, 17, index_two, index_two + content.len() as u32 + 1] {
        payload.extend_from_slice(&value.to_le_bytes());
    }
    payload.push(b'#');
    for offset in offsets {
        payload.extend_from_slice(&offset.to_le_bytes());
    }
    payload.push(b'#');
    payload.extend_from_slice(&content);
    payload.push(b'#');
    std::fs::write(
        &path,
        crate::dictionary::data::chunk_format::build_memory_chunk(&payload).unwrap(),
    )
    .unwrap();
    let mapped = crate::dictionary::data::phrase_library::PhraseLibrary::open(&path).unwrap();
    assert_eq!(mapped.pronunciation_count(1), Some(17));
    assert!(mapped.item(1).is_none());
    let originals: SystemOriginals =
        crate::dictionary::user::LibraryTable::from([(1, SystemLibrary::from_library(mapped))])
            .into();
    let store = UserStore::open_transient(originals, versions(), DictionaryLaw::Pinyin);
    let live = LiveSystemItems::unmasked(store.originals().phrase_libraries(), &store);
    assert_eq!(live.pronunciation_count(0x0100_0001), Lookup::Found(17));
    assert!(live.read(0x0100_0001, |_| ()).found().is_none());
    drop(store);
    std::fs::remove_dir_all(dir).unwrap();
}

/// Basis: policy row 109 (a sparse chunk's whole mapping is kept, then released).
// Unix only: a 4 GiB sparse mapping on a 64-bit host.
#[cfg(all(unix, target_pointer_width = "64"))]
#[test]
fn layout_failed_sparse_library_keeps_and_releases_whole_mapping() {
    let dir = tempdir("layout-failed-whole-map");
    let path = dir.join("sparse.bin");
    let file = std::fs::File::create(&path).unwrap();
    let file_len = (1_u64 << 32) + 8;
    file.set_len(file_len).unwrap();
    drop(file);
    let mapped =
        crate::dictionary::data::phrase_library::PhraseLibrary::open_retaining_layout(&path)
            .unwrap();
    assert!(mapped.is_layout_failed());
    let originals: SystemOriginals =
        crate::dictionary::user::LibraryTable::from([(1, SystemLibrary::from_library(mapped))])
            .into();
    let store = UserStore::open_transient(originals, versions(), DictionaryLaw::Pinyin);
    // Linux only: /proc/self/maps.
    #[cfg(target_os = "linux")]
    {
        let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
        let rows: Vec<_> = maps
            .lines()
            .filter(|line| line.ends_with(path.to_str().unwrap()))
            .collect();
        assert_eq!(
            rows.len(),
            1,
            "one mapping after the failed layout: {rows:?}"
        );
        let fields: Vec<_> = rows[0].split_whitespace().collect();
        assert_eq!(fields[1], "rw-p");
        let (start, end) = fields[0].split_once('-').unwrap();
        let extent =
            u64::from_str_radix(end, 16).unwrap() - u64::from_str_radix(start, 16).unwrap();
        assert!(extent >= file_len, "whole sparse file is mapped");
    }
    assert_eq!(store.system_unigram(0x0100_0001), None);
    drop(store);
    // Linux only: /proc/self/maps.
    #[cfg(target_os = "linux")]
    assert!(
        !std::fs::read_to_string("/proc/self/maps")
            .unwrap()
            .lines()
            .any(|line| line.ends_with(path.to_str().unwrap()))
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// Opens a profile whose `gb_char.dbin` holds `records` over [`originals`].
fn open_with_log(
    name: &str,
    records: &[crate::dictionary::data::user_files::LogRecord],
) -> (PathBuf, UserStore) {
    let payload = crate::dictionary::data::user_files::encode_log_records(records).expect("log");
    open_with_payload(name, originals(), &payload)
}

/// Opens a profile whose `gb_char.dbin` holds the checksummed `payload`.
fn open_with_payload(
    name: &str,
    originals: SystemOriginals,
    payload: &[u8],
) -> (PathBuf, UserStore) {
    let dir = tempdir(name);
    std::fs::write(
        dir.join("gb_char.dbin"),
        crate::dictionary::data::chunk_format::build_memory_chunk(payload).expect("chunk"),
    )
    .expect("write log");
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );
    let store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals,
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    (dir, store)
}

/// Three single-reading items in library 1, slots 1 to 3.
fn three_items() -> [ChunkItem; 3] {
    let ni = PhoneticKey::new(23, 0, 1, 0).to_packed();
    let make = |word: u32, unigram: u32, frequency: u32| ChunkItem {
        phrase: vec![word],
        unigram,
        prons: vec![(vec![ni], frequency)],
    };
    [
        make(0x4f60, 100, 100),
        make(0x597d, 50, 50),
        make(0x4e16, 30, 30),
    ]
}

fn three_item_originals() -> SystemOriginals {
    crate::dictionary::user::LibraryTable::from([(
        1_u8,
        SystemLibrary {
            mapped: None,
            total: 180,
            range_end: 4,
            items: three_items()
                .into_iter()
                .zip(1_u32..)
                .map(|(item, slot)| (slot, item))
                .collect(),
        },
    )])
    .into()
}

/// Basis: `phrase_index.cpp:243-248` (a reload replaces the library's baseline).
#[test]
fn transient_reload_replaces_the_unloaded_system_baseline() {
    let mut store =
        UserStore::open_transient(three_item_originals(), versions(), DictionaryLaw::Pinyin);
    let token = crate::dictionary::vocab::phrase_index_make_token(1, 2);
    assert_eq!(store.system_unigram(token), Some(50));
    let mut items = three_items();
    items[1].unigram = 57;
    let replacement = crate::dictionary::user::LibraryTable::from([(
        1_u8,
        SystemLibrary {
            mapped: None,
            total: 187,
            range_end: 4,
            items: items
                .into_iter()
                .zip(1_u32..)
                .map(|(item, slot)| (slot, item))
                .collect(),
        },
    )]);
    store.load_system_libraries(replacement.into());
    assert_eq!(store.system_unigram(token), Some(57));
    assert_eq!(
        Some(crate::dictionary::user::tests::test_session::library_total(
            &store, 1
        )),
        Some(187)
    );
}

/// Basis: `phrase_index.cpp:243-248` (a reload replaces the baseline the import merges into).
#[test]
fn an_import_after_a_transient_reload_merges_into_the_replacement() {
    let mut store =
        UserStore::open_transient(three_item_originals(), versions(), DictionaryLaw::Pinyin);
    let token = crate::dictionary::vocab::phrase_index_make_token(1, 2);
    let ni3 = PhoneticKey::new(23, 0, 1, 0).with_tone(3).to_packed();
    let mut items = three_items();
    items[1].prons = vec![(vec![ni3], 50)];
    let replacement = crate::dictionary::user::LibraryTable::from([(
        1_u8,
        SystemLibrary {
            mapped: None,
            total: 180,
            range_end: 4,
            items: items
                .into_iter()
                .zip(1_u32..)
                .map(|(item, slot)| (slot, item))
                .collect(),
        },
    )]);
    store.load_system_libraries(replacement.into());
    let keys = packed_to_pinyin_keys(&[ni3]).expect("keys");
    store
        .add_system_phrase_in(1, Some(token), &"好".into(), &keys, Some(1))
        .expect("import");
    assert_eq!(
        store.with_effective_system_item(token, |item| item.prons.clone()),
        Some(vec![(vec![ni3], 51)])
    );
}

/// The `(origin, first reading's frequency)` of one token, or its state.
fn frequency_of(
    store: &UserStore,
    token: u32,
) -> crate::dictionary::user::Lookup<(crate::dictionary::user::ItemOrigin, u32)> {
    let unloaded = 0;
    let libraries = store.originals().phrase_libraries();
    crate::dictionary::user::LiveSystemItems::new(libraries, store, unloaded).read(token, |item| {
        (
            item.origin(),
            item.pronunciation(0).map_or(0, |reading| reading.frequency),
        )
    })
}

/// Basis: `074a2219 phrase_index.cpp:486-500` (the over-read header is written in place);
/// policy row 130 (its item passes the content end: no item, the count inside the content
/// stays readable); the records around it apply.
#[test]
fn an_over_read_item_answers_no_item_and_the_records_around_it_stay() {
    use crate::dictionary::data::phrase_library::encode_phrase_item;
    use crate::dictionary::data::user_files::LogRecord;
    use crate::dictionary::user::{ItemOrigin, Lookup};
    let items = three_items();
    let encode = |item: &ChunkItem| encode_phrase_item(item).expect("item");
    let (mut first, mut third) = (items[0].clone(), items[2].clone());
    first.prons[0].1 += 7;
    third.prons[0].1 += 9;
    let mut fourth = items[0].clone();
    fourth.phrase = vec![0x754c];
    fourth.prons[0].1 = 11;
    let mut over = encode(&items[1]);
    over[0] = 255;
    over[1] = 255;
    let records = [
        LogRecord::ModifyHeader {
            old_total: 180,
            new_total: 180,
        },
        LogRecord::Modify {
            token: 1,
            old_item: encode(&items[0]),
            new_item: encode(&first),
        },
        LogRecord::Modify {
            token: 2,
            old_item: encode(&items[1]),
            new_item: over,
        },
        LogRecord::Modify {
            token: 3,
            old_item: encode(&items[2]),
            new_item: encode(&third),
        },
        LogRecord::Add {
            token: crate::dictionary::vocab::phrase_index_make_token(1, 4),
            new_item: encode(&fourth),
        },
    ];
    let payload = crate::dictionary::data::user_files::encode_log_records(&records).expect("log");
    let shipped_dir = tempdir("over-read-shipped");
    let shipped_path = shipped_dir.join("gb_char.bin");
    let shipped: Vec<_> = items
        .iter()
        .zip(1_u32..)
        .map(|(item, slot)| (slot, item))
        .collect();
    std::fs::write(
        &shipped_path,
        crate::dictionary::data::phrase_library::build_chunk(&shipped).expect("chunk"),
    )
    .expect("write shipped chunk");
    let library = crate::dictionary::data::phrase_library::PhraseLibrary::open(&shipped_path)
        .expect("open shipped chunk");
    let originals = crate::dictionary::user::LibraryTable::from([(
        1_u8,
        SystemLibrary {
            total: library.total_freq(),
            range_end: library.token_range().end,
            items: BTreeMap::new(),
            mapped: Some(library),
        },
    )])
    .into();
    let (dir, store) = open_with_payload("over-read-item", originals, &payload);
    let token = |slot: u32| crate::dictionary::vocab::phrase_index_make_token(1, slot);
    assert_eq!(
        frequency_of(&store, token(1)),
        Lookup::Found((ItemOrigin::Overlay, 107))
    );
    assert_eq!(frequency_of(&store, token(2)), Lookup::Absent);
    assert!(store.system_item_removed(token(2)));
    let unloaded = 0;
    let live = crate::dictionary::user::LiveSystemItems::new(
        store.originals().phrase_libraries(),
        &store,
        unloaded,
    );
    assert_eq!(live.read(token(2), |_| ()), Lookup::Absent);
    assert_eq!(live.pronunciation_count(token(2)), Lookup::Found(255));
    assert_eq!(
        frequency_of(&store, token(3)),
        Lookup::Found((ItemOrigin::Overlay, 39))
    );
    assert_eq!(
        frequency_of(&store, token(4)),
        Lookup::Found((ItemOrigin::Overlay, 11))
    );
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
    std::fs::remove_dir_all(shipped_dir).expect("cleanup shipped chunk");
}

/// Basis: `phrase_index.cpp:439-517` (the replayed MODIFY and REMOVE are the session's items).
#[test]
fn session_owns_the_replayed_overrides_it_was_opened_with() {
    use crate::dictionary::data::phrase_library::encode_phrase_item;
    use crate::dictionary::data::user_files::LogRecord;
    let original = ChunkItem {
        phrase: vec![0x4f60],
        unigram: 100,
        prons: vec![(vec![PhoneticKey::new(23, 0, 1, 0).to_packed()], 100)],
    };
    let mut modified = original.clone();
    modified.prons[0].1 += 7;
    let modify = [
        LogRecord::ModifyHeader {
            old_total: 100,
            new_total: 100,
        },
        LogRecord::Modify {
            token: 1,
            old_item: encode_phrase_item(&original).expect("old"),
            new_item: encode_phrase_item(&modified).expect("new"),
        },
    ];
    let (dir, mut store) = open_with_log("owned-overrides-modify", &modify);
    let token = crate::dictionary::vocab::phrase_index_make_token(1, 1);
    let live = store.live_system_changes(&originals());
    assert_eq!(live.len(), 1);
    assert_eq!(live.get(&token), Some(&Some(modified.clone())));
    assert!(store.has_system_items());
    store.save_reporting().expect("save");
    drop(store);
    let reopened = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("reopen");
    assert_eq!(reopened.live_system_changes(&originals()), live);
    assert!(reopened.has_system_items());
    drop(reopened);
    std::fs::remove_dir_all(dir).expect("cleanup");

    let remove = [
        LogRecord::ModifyHeader {
            old_total: 100,
            new_total: 0,
        },
        LogRecord::Remove {
            token: 1,
            old_item: encode_phrase_item(&original).expect("old"),
        },
    ];
    let (dir, store) = open_with_log("owned-overrides-remove", &remove);
    assert_eq!(
        store.live_system_changes(&originals()),
        BTreeMap::from([(token, None)])
    );
    assert!(store.has_system_items());
    assert!(store.system_item_removed(token));
    assert!(store.system_item_removed(token + 1));
    let state = export_state(&store, &originals()).expect("export");
    assert_eq!(state.system_overrides[&1].get(&1), Some(&None));
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");

    let dir = tempdir("owned-overrides-none");
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );
    let store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    assert!(store.live_system_changes(&originals()).is_empty());
    assert!(store.has_system_items());
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: policy row 98 (whole items are read; a mask over a partial tail refuses).
#[test]
fn partial_bigram_reads_complete_items_and_refuses_unsafe_mask() {
    let dir = tempdir("partial-gram-mask");
    let key = 1_u32.to_le_bytes();
    let mut value = 7_u32.to_le_bytes().to_vec();
    value.extend_from_slice(&9_u32.to_le_bytes());
    value.extend_from_slice(&7_u32.to_le_bytes());
    value.extend_from_slice(&[0xa5, 0x5a, 0x01]);
    crate::dictionary::user::native_fixture::craft_user_bigram(
        &dir.join("user_bigram.db"),
        &[(key.to_vec(), value.clone())],
    );
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );

    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    assert_eq!(store.bigram_total(1).expect("total"), 7);
    assert_eq!(store.bigram_count(1, 9).expect("complete item"), 7);
    assert_eq!(store.bigram_count(1, 10).expect("absent item"), 0);
    assert!(store.has_oob_bigram_value_for(1));
    assert!(matches!(
        store.mask_out(u32::MAX, 0),
        Err(UserStoreError::PartialUserBigramTail)
    ));
    assert_eq!(store.bigram_total(1).expect("unchanged total"), 7);
    assert_eq!(store.bigram_count(1, 9).expect("unchanged item"), 7);
    let raw = persistence::load_user_bigram_db(&dir).expect("raw container");
    assert_eq!(gram(&raw, &key).expect("raw get"), Some(value));

    drop(raw);
    store.mask_out(u32::MAX, 1).expect("whole-key mask");
    assert_eq!(store.bigram_total(1).expect("masked total"), 0);
    assert_eq!(store.bigram_count(1, 9).expect("masked item"), 0);
    let live_after_mask = store.has_oob_bigram_value_for(1);
    store.mark_modified();
    store.save_reporting().expect("save masked gram");
    let raw = persistence::load_user_bigram_db(&dir).expect("raw masked container");
    let persisted_after_mask = gram(&raw, &key).expect("raw masked get");
    assert_eq!(
        live_after_mask,
        persisted_after_mask
            .as_ref()
            .is_some_and(|bytes| bytes.len() >= 4 && !(bytes.len() - 4).is_multiple_of(8))
    );
    drop(raw);
    drop(store);
    let itemless = [7_u32.to_le_bytes().as_slice(), &[0xa5, 0x5a]].concat();
    crate::dictionary::user::native_fixture::craft_user_bigram(
        &dir.join("user_bigram.db"),
        &[(key.to_vec(), itemless.clone())],
    );
    let store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("reopen");
    assert_eq!(store.bigram_total(1).expect("itemless total"), 7);
    assert_eq!(store.bigram_count(1, 9).expect("itemless count"), 0);
    assert!(store.has_oob_bigram_value_for(1));
    let raw = persistence::load_user_bigram_db(&dir).expect("raw itemless container");
    assert_eq!(gram(&raw, &key).expect("raw itemless get"), Some(itemless));
    drop(raw);
    drop(store);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: policy row 100 (training over a partial tail refuses and changes nothing).
#[test]
fn training_over_a_partial_tail_refuses_and_keeps_the_raw_value() {
    let dir = tempdir("partial-gram-train");
    let key = 1_u32.to_le_bytes();
    let mut value = 7_u32.to_le_bytes().to_vec();
    value.extend_from_slice(&9_u32.to_le_bytes());
    value.extend_from_slice(&7_u32.to_le_bytes());
    value.extend_from_slice(&[0xa5, 0x5a, 0x01]);
    crate::dictionary::user::native_fixture::craft_user_bigram(
        &dir.join("user_bigram.db"),
        &[(key.to_vec(), value.clone())],
    );
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );

    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    assert!(store.has_oob_bigram_value_for(1));
    for refused in [
        store.observe_selection(1, 0x0100_0001),
        store.observe_predicted(1, 0x0100_0001),
    ] {
        assert!(matches!(
            refused,
            Err(UserStoreError::PartialUserBigramTail)
        ));
    }
    assert_eq!(store.bigram_total(1).expect("total"), 7);
    assert_eq!(store.bigram_count(1, 9).expect("item"), 7);
    assert_eq!(store.bigram_count(1, 0x0100_0001).expect("cur"), 0);
    store
        .observe_selection(2, 0x0100_0001)
        .expect("clean predecessor trains");
    store
        .observe_predicted(2, 0x0100_0001)
        .expect("clean predecessor accepts a predicted candidate");
    store.save_reporting().expect("save");
    drop(store);

    let raw = persistence::load_user_bigram_db(&dir).expect("raw container");
    assert_eq!(gram(&raw, &key).expect("raw get"), Some(value.clone()));
    drop(raw);
    let store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("reopen");
    assert!(store.has_oob_bigram_value_for(1));
    assert_eq!(store.bigram_total(1).expect("reopened total"), 7);
    drop(store);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: `phonetic_lookup.h:884`, `pinyin.cpp:2609-2612,2630`, `memory_chunk.h:390` (the predicted unigram add comes first).
#[test]
fn a_short_predecessor_value_is_the_fault_of_both_training_paths() {
    let dir = tempdir("short-gram-train");
    let short = vec![0xa5, 0x5a, 0x01];
    crate::dictionary::user::native_fixture::craft_user_bigram(
        &dir.join("user_bigram.db"),
        &[(1_u32.to_le_bytes().to_vec(), short.clone())],
    );
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    let generation = store.generation();
    assert!(matches!(
        store.observe_selection(1, 0x0100_0001),
        Err(UserStoreError::ShortUserBigramValue)
    ));
    assert_eq!(store.generation(), generation, "training wrote nothing");
    assert_eq!(store.system_unigram(0x0100_0001), Some(100));
    assert!(matches!(
        store.observe_predicted(1, 0x0100_0001),
        Err(UserStoreError::ShortUserBigramValue)
    ));
    assert_eq!(
        store.system_unigram(0x0100_0001),
        Some(100 + 483),
        "the predicted unigram add precedes the bigram load"
    );
    assert_eq!(store.bigram_row(1).expect("row"), Some(short));
    drop(store);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: `pinyin.cpp:399-401` (the grams live in the container, not in the reloaded tables).
#[test]
fn grams_stay_readable_after_a_system_reload_empties_the_tables() {
    let dir = tempdir("reload-keeps-grams");
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    store
        .observe_selection(1, 0x0100_0001)
        .expect("train a system token");
    let gram = store.bigram_row(1).expect("row");
    assert!(gram.is_some());
    store.reload_system_libraries(originals(), 0xffff_ffff, 0x0100_0002);
    assert_eq!(store.system_unigram(0x0100_0001), Some(100));
    assert_eq!(store.bigram_row(1).expect("row"), gram);
    assert_eq!(store.bigram_count(1, 0x0100_0001).expect("count"), 69);
    drop(store);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: `phonetic_lookup.h:888-903` (a step on an unsorted gram keeps the
/// stored gram order or refuses before it writes).
#[test]
fn a_training_step_keeps_the_stored_gram_order() {
    let dir = tempdir("set-freq-miss");
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );

    let token = |n: u32| 0x0100_0000 | n;
    let gram = crate::dictionary::single_gram::encode_single_gram(
        5,
        &[
            (token(1), 1),
            (token(2), 1),
            (token(3), 1),
            (token(6), 1),
            (token(4), 1),
        ],
    );
    crate::dictionary::user::native_fixture::craft_user_bigram(
        &dir.join("user_bigram.db"),
        &[(u32::to_le_bytes(2).to_vec(), gram.clone())],
    );
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    let generation = store.generation();
    let applied = store.observe_selection(2, token(5));
    let refused = matches!(applied, Err(UserStoreError::TrainingSetFreqMiss));
    assert!(applied.is_ok() || refused);
    if refused {
        assert!(matches!(applied, Err(UserStoreError::TrainingSetFreqMiss)));
        assert_eq!(store.generation(), generation, "a refusal writes nothing");
        assert_eq!(store.system_unigram(token(1)), Some(100));
        assert_eq!(store.system_unigram(token(5)), None);
        assert_eq!(store.bigram_row(2).expect("row"), Some(gram));
        assert!(!store.is_modified());
    } else {
        let trained = store.bigram_row(2).expect("row").expect("stored gram");
        let original: Vec<_> = crate::dictionary::single_gram::retrieve_all(&gram).collect();
        let retained: Vec<_> = crate::dictionary::single_gram::retrieve_all(&trained)
            .filter(|&(item, _)| item != token(5))
            .collect();
        assert_eq!(retained, original);
        assert_eq!(store.bigram_count(2, token(5)).expect("trained count"), 69);
        assert!(store.is_modified());
    }
    drop(store);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: register "Stored gram partitions: training" (`074a2219 phonetic_lookup.h:888-903`).
#[test]
fn training_preserves_a_partitioned_unsorted_gram_and_its_duplicates() {
    let dir = tempdir("unsorted-gram-train");
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );

    let (high, low) = (0x0100_0009_u32, 0x0100_0001_u32);
    let gram = crate::dictionary::single_gram::encode_single_gram;
    crate::dictionary::user::native_fixture::craft_user_bigram(
        &dir.join("user_bigram.db"),
        &[(
            u32::to_le_bytes(2).to_vec(),
            gram(10, &[(high, 4), (low, 6)]),
        )],
    );
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    assert_eq!(store.bigram_count(2, low).expect("miss"), 0);
    assert_eq!(store.observe_selection(2, low).expect("train"), 69);
    assert_eq!(
        store.bigram_row(2).expect("row"),
        Some(gram(79, &[(low, 69), (high, 4), (low, 6)]))
    );
    assert_eq!(store.observe_selection(2, low).expect("train"), 138);
    assert_eq!(
        store.bigram_row(2).expect("row"),
        Some(gram(217, &[(low, 207), (high, 4), (low, 6)]))
    );
    drop(store);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: `pinyin.cpp:3743,3766` (the missing-item assert comes before the mask reads a gram).
#[test]
fn a_removal_assert_comes_before_the_bigram_fault() {
    let dir = tempdir("remove-assert-before-bigram");

    crate::dictionary::user::native_fixture::craft_user_bigram(
        &dir.join("user_bigram.db"),
        &[(u32::to_le_bytes(1).to_vec(), vec![1, 0, 0])],
    );
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    let absent = crate::dictionary::vocab::phrase_index_make_token(
        crate::dictionary::vocab::USER_DICTIONARY,
        0x0000_0042,
    );
    assert!(matches!(store.remove_user_phrase(absent), Ok(false)));
    drop(store);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: policy row 98 (the guard reads the value the container kept after the mask).
#[test]
fn partial_tail_guard_tracks_an_in_session_mask_result() {
    let dir = tempdir("partial-gram-live-mask");
    let key = 1_u32.to_le_bytes();
    let value = [
        7_u32.to_le_bytes().as_slice(),
        9_u32.to_le_bytes().as_slice(),
        7_u32.to_le_bytes().as_slice(),
    ]
    .concat();
    crate::dictionary::user::native_fixture::craft_user_bigram(
        &dir.join("user_bigram.db"),
        &[(key.to_vec(), value)],
    );
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );

    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    assert!(!store.has_oob_bigram_value_for(1));
    assert_eq!(store.bigram_count(1, 9).expect("initial item"), 7);
    store.mask_out(u32::MAX, 1).expect("whole-key mask");
    let live = store.bigram_row(1).expect("live row");
    let live_after_mask = store.has_oob_bigram_value_for(1);
    let partial = |gram: &[u8]| gram.len() >= 4 && !(gram.len() - 4).is_multiple_of(8);
    assert_eq!(live_after_mask, live.as_deref().is_some_and(partial));
    assert_eq!(
        store.bigram_count(1, 9).expect("masked item"),
        live.as_deref()
            .and_then(|gram| crate::dictionary::single_gram::get_freq(gram, 9))
            .map_or(0, u64::from)
    );
    store.mark_modified();
    store.save_reporting().expect("save masked gram");
    let raw = persistence::load_user_bigram_db(&dir).expect("raw masked container");
    let persisted_after_mask = gram(&raw, &key).expect("raw masked get");
    match persisted_after_mask {
        Some(bytes) => {
            assert!(bytes.len() >= 4 && !(bytes.len() - 4).is_multiple_of(8));
            assert!(
                live_after_mask,
                "retained partial value was missed immediately"
            );
        }
        None => assert!(!live_after_mask, "removed value stayed marked"),
    }
    drop(raw);

    drop(store);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: `074a2219 ngram_tkrzwdb.cpp:160-211` (`get_all_items` asserts on a non-token key before any gram;
/// `pinyin.cpp:779`, the bigram export begin's one walk).
#[test]
fn a_non_token_bigram_key_is_the_masks_first_fault() {
    let dir = tempdir("non-token-key-before-gram-faults");
    let key = 1_u32.to_le_bytes();
    let mut value = 7_u32.to_le_bytes().to_vec();
    value.extend_from_slice(&9_u32.to_le_bytes());
    value.extend_from_slice(&7_u32.to_le_bytes());
    value.extend_from_slice(&[0xa5, 0x5a, 0x01]);
    crate::dictionary::user::native_fixture::craft_user_bigram(
        &dir.join("user_bigram.db"),
        &[
            (key.to_vec(), value.clone()),
            (vec![1, 2, 3], 7_u32.to_le_bytes().to_vec()),
        ],
    );
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );

    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    assert!(matches!(
        store.check_mask_out(u32::MAX, 0),
        Err(UserStoreError::NonTokenUserBigramKey)
    ));
    assert!(matches!(
        store.mask_out(u32::MAX, 0),
        Err(UserStoreError::NonTokenUserBigramKey)
    ));
    assert_eq!(store.bigram_count(1, 9).expect("unchanged item"), 7);
    // The export begin's one walk meets the same key and asserts.
    assert_eq!(store.bigram_export_predecessors().expect("keys"), None);
    assert_eq!(store.bigram_predecessors().expect("keys"), [1]);
    drop(store);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: policy row 85 (`memory_chunk.h:390`: a value shorter than a total).
#[test]
fn short_bigram_guard_reads_the_live_raw_value() {
    let dir = tempdir("short-gram-live-guard");
    let key = 1_u32.to_le_bytes();
    crate::dictionary::user::native_fixture::craft_user_bigram(
        &dir.join("user_bigram.db"),
        &[(key.to_vec(), vec![0xa5, 0x5a, 0x01])],
    );
    assert!(
        crate::dictionary::data::user_files::UserTableInfo::conform_to(&versions())
            .save(dir.join("user.conf").as_path())
    );

    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    assert!(store.has_short_bigram_value_for(1));
    assert_eq!(
        store.bigram_row(1).expect("raw row"),
        Some(vec![0xa5, 0x5a, 0x01])
    );
    assert_eq!(store.bigram_total(1).expect("no total"), 0);
    assert!(matches!(
        store.mask_out(u32::MAX, 0),
        Err(UserStoreError::ShortUserBigramValue)
    ));
    let raw = persistence::load_user_bigram_db(&dir).expect("raw container");
    assert_eq!(
        gram(&raw, &key).expect("raw get"),
        Some(vec![0xa5, 0x5a, 0x01])
    );
    drop(raw);

    store
        .mask_out(u32::MAX, 1)
        .expect("remove the short predecessor");
    store.observe_selection(1, 9).expect("train a whole gram");
    assert!(!store.has_short_bigram_value_for(1));
    assert_eq!(store.bigram_total(1).expect("new total"), 69);
    assert_eq!(store.bigram_count(1, 9).expect("new item"), 69);
    store.mask_out(u32::MAX, 0).expect("safe mask");
    drop(store);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: `phrase_index.cpp:745`, `phrase_index_logger.h:202,245` (each masked-walk fault).
#[test]
fn mask_out_replays_the_log_it_reads_and_returns_its_faults() {
    use crate::dictionary::data::chunk_format::build_memory_chunk;
    use crate::dictionary::data::phrase_library::encode_phrase_item;
    use crate::dictionary::data::user_files::{LogRecord, encode_log_records};

    let dir = tempdir("mask-faults");
    let original = originals();
    let old = original[&1].item(1).expect("original item");
    let mut new = old.clone();
    new.phrase = vec![0x9f98];
    let header = LogRecord::ModifyHeader {
        old_total: 100,
        new_total: 100,
    };
    let modify = LogRecord::Modify {
        token: 1,
        old_item: encode_phrase_item(&old).expect("old item"),
        new_item: encode_phrase_item(&new).expect("new item"),
    };
    let valid = encode_log_records(&[header.clone(), modify.clone()]).expect("valid log");
    let mut non_null_header =
        encode_log_records(&[modify.clone(), header.clone()]).expect("header");
    let at = non_null_header.len() - 18 + 4;
    non_null_header[at..at + 4].copy_from_slice(&1_u32.to_le_bytes());
    let duplicate_headers =
        encode_log_records(&[header.clone(), header.clone()]).expect("duplicate headers");
    let surviving_add = encode_log_records(&[
        header.clone(),
        LogRecord::Add {
            token: 2,
            new_item: encode_phrase_item(&new).expect("added item"),
        },
    ])
    .expect("surviving ADD");
    let surviving_remove = encode_log_records(&[
        header.clone(),
        LogRecord::Remove {
            token: 1,
            old_item: encode_phrase_item(&old).expect("removed item"),
        },
    ])
    .expect("surviving REMOVE");
    let short_kept = encode_log_records(&[
        header.clone(),
        LogRecord::Add {
            token: 2,
            new_item: encode_phrase_item(&new).expect("added item"),
        },
        LogRecord::Modify {
            token: 3,
            old_item: vec![0; 5],
            new_item: vec![0; 6],
        },
    ])
    .expect("short kept payload");
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        original.fixture_copy(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    let path = dir.join("gb_char.dbin");
    for (log, site) in [
        (non_null_header, "phrase_index_logger.h:202"),
        (duplicate_headers, "phrase_index.cpp:745"),
        (surviving_add, "phrase_index_logger.h:245, :257"),
        (surviving_remove, "phrase_index_logger.h:245, :257"),
        (short_kept, "memory_chunk.h:390"),
    ] {
        std::fs::write(&path, build_memory_chunk(&log).expect("frame")).expect("log");
        assert_eq!(
            crate::util::tests::pin_site_of(|| {
                store.reload_system_libraries(original.fixture_copy(), 0x00ff_ffff, 0);
            }),
            Err(site.to_owned())
        );
    }
    std::fs::write(&path, build_memory_chunk(&valid).expect("frame")).expect("log");
    store.mask_out(0x00ff_ffff, 0).expect("mask tables");
    store.reload_system_libraries(original.fixture_copy(), 0x00ff_ffff, 0);
    assert_eq!(
        store.system_item_override(0x0100_0001).expect("override"),
        new,
    );
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Library 1's ADD of slot 2 and MODIFY of slot 1 (你 to 龘), with the
/// header first when `header` is true.
fn add_and_modify_log(header: bool) -> Vec<u8> {
    use crate::dictionary::data::chunk_format::build_memory_chunk;
    use crate::dictionary::data::phrase_library::encode_phrase_item;
    use crate::dictionary::data::user_files::{LogRecord, encode_log_records};

    let old = originals()[&1].item(1).expect("original item");
    let mut new = old.clone();
    new.phrase = vec![0x9f98];
    let mut records = Vec::new();
    if header {
        records.push(LogRecord::ModifyHeader {
            old_total: 100,
            new_total: 100,
        });
    }
    records.push(LogRecord::Add {
        token: 2,
        new_item: encode_phrase_item(&new).expect("added item"),
    });
    records.push(LogRecord::Modify {
        token: 1,
        old_item: encode_phrase_item(&old).expect("old item"),
        new_item: encode_phrase_item(&new).expect("new item"),
    });
    build_memory_chunk(&encode_log_records(&records).expect("log")).expect("frame")
}

/// The replayed phrase of slot 1 (`None` keeps the original 你) and the
/// unigram of slot 2 in library 1.
fn slot_state(store: &UserStore) -> (Option<Vec<u32>>, Option<u32>) {
    let item = store.system_item_override(0x0100_0001);
    (
        item.map(|item| item.phrase),
        store.system_unigram(0x0100_0002),
    )
}

/// Basis: `phrase_index_logger.h` `_peek_header` (a log with no header is empty).
#[test]
fn a_masked_log_with_no_header_replays_nothing() {
    let dir = tempdir("mask-no-header");
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    std::fs::write(dir.join("gb_char.dbin"), add_and_modify_log(false)).expect("log");
    store.reload_system_libraries(originals(), 0x00ff_ffff, 0);
    assert_eq!(slot_state(&store), (None, None));
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `phrase_index.cpp:770-771` (a selected ADD is dropped; the walk keeps the rest).
#[test]
fn a_mask_on_an_add_token_drops_the_add_and_keeps_the_records_after_it() {
    let dir = tempdir("mask-selected-add");
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    std::fs::write(dir.join("gb_char.dbin"), add_and_modify_log(true)).expect("log");
    store.reload_system_libraries(originals(), 0x00ff_ffff, 2);
    assert_eq!(slot_state(&store), (Some(vec![0x9f98]), None));
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `phrase_index.cpp:309-312` (an unselected library reloads without its log).
#[test]
fn a_library_the_mask_does_not_select_reloads_without_its_log() {
    let dir = tempdir("mask-unselected-library");
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    std::fs::write(dir.join("gb_char.dbin"), add_and_modify_log(true)).expect("log");
    store.load_system_libraries(originals());
    assert_eq!(slot_state(&store), (Some(vec![0x9f98]), Some(100)));
    store.reload_system_libraries(originals(), 0xffff_ffff, 0);
    assert_eq!(slot_state(&store), (None, None));
    assert_eq!(
        store.add_unigram_outcome(0x0100_0002, 7),
        crate::dictionary::user::UnigramAdd::Missing
    );
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `phonetic_lookup.h:868-929` (each path trains each matching reading, tone 0 matching any).
#[test]
fn trained_pronunciations_reopen_with_tones_and_path_multiplicity() {
    use crate::dictionary::model::UserModel;
    let dir = tempdir("trained-prons");
    let mut base = originals();
    let item = base
        .get_mut(&1)
        .expect("library")
        .items
        .get_mut(&1)
        .expect("item");
    let key = PhoneticKey::from_packed(item.prons[0].0[0]);
    let other = PhoneticKey::from_pinyin("jin").expect("key");
    item.prons = vec![
        (vec![key.with_tone(2).to_packed()], 100),
        (vec![key.with_tone(3).to_packed()], 200),
        (vec![other.to_packed()], 300),
    ];
    let token = 0x0100_0001;
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            base.fixture_copy(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("open");
        let mut paths = vec![vec![key.with_tone(2)]].into_iter();
        UserModel::observe_with_keys(
            &mut store,
            None,
            &token,
            &mut crate::dictionary::model::lent(&mut paths),
        )
        .expect("train");
        let state = export_state(&store, &base).expect("state");
        assert_eq!(
            state.system_overrides[&1][&1]
                .as_ref()
                .expect("item")
                .prons
                .iter()
                .map(|p| p.1)
                .collect::<Vec<_>>(),
            [169, 200, 300]
        );
        assert_eq!(
            store.with_effective_system_item(token, |item| item
                .prons
                .iter()
                .map(|(_, count)| *count)
                .collect::<Vec<_>>()),
            Some([169, 200, 300].to_vec())
        );
        store.save_reporting().expect("save");
    }
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            base.fixture_copy(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("reopen");
        let mut paths = vec![vec![key.with_tone(0)], vec![key.with_tone(0)]].into_iter();
        UserModel::observe_with_keys(
            &mut store,
            None,
            &token,
            &mut crate::dictionary::model::lent(&mut paths),
        )
        .expect("retrain");
        let state = export_state(&store, &base).expect("state");
        assert_eq!(
            state.system_overrides[&1][&1]
                .as_ref()
                .expect("item")
                .prons
                .iter()
                .map(|p| p.1)
                .collect::<Vec<_>>(),
            [445, 476, 300]
        );
        assert_eq!(
            store.with_effective_system_item(token, |item| item
                .prons
                .iter()
                .map(|(_, count)| *count)
                .collect::<Vec<_>>()),
            Some([445, 476, 300].to_vec())
        );
        store.save_reporting().expect("save");
    }
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `phrase_index.cpp:56-143` (import and training move the live counts once).
#[test]
fn live_system_readings_train_import_and_replay_without_double_counting() {
    use crate::dictionary::model::UserModel;
    let dir = tempdir("live-system-readings");
    let mut base = originals();
    let ni = PhoneticKey::from_pinyin("ni").expect("ni");
    base.get_mut(&1)
        .expect("library")
        .items
        .get_mut(&1)
        .expect("item")
        .prons = vec![(vec![ni.with_tone(3).to_packed()], 100)];
    let token = 0x0100_0001;
    let dense = |tone| packed_to_pinyin_keys(&[ni.with_tone(tone).to_packed()]).expect("dense");
    let counts = |store: &UserStore| {
        store
            .with_effective_system_item(token, |item| {
                item.prons
                    .iter()
                    .map(|(_, count)| *count)
                    .collect::<Vec<_>>()
            })
            .expect("live")
    };
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            base.fixture_copy(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("open");
        store
            .add_system_phrase_in(1, Some(token), &"你".into(), &dense(2), Some(20))
            .expect("extra reading");
        UserModel::observe_with_keys(
            &mut store,
            None,
            &token,
            &mut crate::dictionary::model::lent([vec![ni.with_tone(2)]]),
        )
        .expect("train extra");
        assert_eq!(counts(&store), [100, 89]);
        store
            .add_system_phrase_in(1, Some(token), &"你".into(), &dense(2), Some(7))
            .expect("import after training");
        assert_eq!(counts(&store), [100, 96]);
        store.save_reporting().expect("save");
    }
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            base,
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("reopen");
        assert_eq!(counts(&store), [100, 96]);
        UserModel::observe_with_keys(
            &mut store,
            None,
            &token,
            &mut crate::dictionary::model::lent([vec![ni.with_tone(2)]]),
        )
        .expect("train replay");
        assert_eq!(counts(&store), [100, 234]);
        store.save_reporting().expect("save again");
    }
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: policy row 102 (a reload merges only the saved log).
#[test]
fn reloading_a_system_library_drops_the_unsaved_session() {
    let dir = tempdir("reload-drops-session");
    let mut base = originals();
    let ni = PhoneticKey::from_pinyin("ni").expect("ni");
    base.get_mut(&1)
        .expect("library")
        .items
        .get_mut(&1)
        .expect("item")
        .prons = vec![(vec![ni.with_tone(3).to_packed()], 100)];
    let dense = |tone| packed_to_pinyin_keys(&[ni.with_tone(tone).to_packed()]).expect("dense");
    let counts = |store: &UserStore| {
        store
            .with_effective_system_item(0x0100_0001, |item| {
                item.prons
                    .iter()
                    .map(|(_, count)| *count)
                    .collect::<Vec<_>>()
            })
            .expect("live")
    };
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        base.fixture_copy(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    store
        .add_system_phrase_in(1, Some(0x0100_0001), &"你".into(), &dense(2), Some(20))
        .expect("saved reading");
    store.mark_modified();
    store.save_reporting().expect("save");
    store
        .add_system_phrase_in(1, Some(0x0100_0001), &"你".into(), &dense(4), Some(30))
        .expect("unsaved reading");
    let saved = counts(&store);
    assert_eq!(saved.len(), 3, "the unsaved reading is live");
    store.load_system_libraries(base.fixture_copy());
    assert_eq!(counts(&store).len(), 2);
    store.unload_system_libraries(base.fixture_copy());
    assert!(store.system_item_override(0x0100_0001).is_none());
    store.load_system_libraries(base);
    assert_eq!(counts(&store).len(), 2);
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `074a2219 phrase_index.cpp:453-459,503-514` (an empty ADD survives reload, save and reopen).
#[test]
fn persisted_empty_add_survives_reload_save_and_reopen() {
    use crate::dictionary::data::user_files::LogRecord;
    {
        let prons = vec![(vec![], 13), (vec![], 5)];
        let item = ChunkItem {
            phrase: vec![],
            unigram: 37,
            prons,
        };
        let records = [
            LogRecord::ModifyHeader {
                old_total: 100,
                new_total: 137,
            },
            LogRecord::Add {
                token: 9,
                new_item: crate::dictionary::user::persistence::journal_item_bytes(&item),
            },
        ];
        let (dir, mut store) = open_with_log("persisted-empty-add", &records);
        let token = 0x0100_0009;
        let observe = |store: &UserStore| {
            assert_eq!(
                store.with_user_item(token, |item| item
                    .phrase_codes()
                    .collect::<Option<Vec<u32>>>()),
                Some(Some(vec![]))
            );
            assert_eq!(store.unigram_delta(token), 37);
            assert_eq!(store.system_item_override(token), Some(item.clone()));
            assert_eq!(
                store.user_pronunciation_count(token),
                Some(item.prons.len() as u32)
            );
            for (nth, _) in item.prons.iter().enumerate() {
                assert_eq!(
                    store.with_nth_pronunciation_words(token, nth, |_, words| words
                        .map(<[u8]>::to_vec)),
                    Some(Some(vec![]))
                );
            }
        };
        let facade = |store: &UserStore| {
            u64::from(crate::dictionary::user::tests::test_session::library_total(
                store, 1,
            ))
            .wrapping_add(store.unigram_total())
        };
        observe(&store);
        assert_eq!(
            Some(crate::dictionary::user::tests::test_session::library_total(
                &store, 1
            )),
            Some(174)
        );
        assert_eq!(store.unigram_total(), 0);
        store.unload_system_libraries(originals());
        assert!(store.with_user_item(token, |_| ()).is_none());
        assert!(store.system_item_override(token).is_none());
        store.load_system_libraries(originals());
        observe(&store);
        assert_eq!(facade(&store), 174);
        store.mark_modified();
        store.save_reporting().unwrap();
        observe(&store);
        assert_eq!(
            Some(crate::dictionary::user::tests::test_session::library_total(
                &store, 1
            )),
            Some(137),
            "save compacts the sub-index only"
        );
        assert_eq!(facade(&store), 174, "the facade keeps what it held");
        let exported = export_state(&store, &originals()).unwrap();
        assert_eq!(exported.system_overrides[&1][&9], Some(item.clone()));
        drop(store);
        let reopened = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .unwrap();
        observe(&reopened);
        drop(reopened);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// Basis: Rust contract (the stored-count fast path equals the decoded readings).
#[test]
fn stored_pronunciation_counts_follow_committed_item_changes() {
    let dir = tempdir("stored-pronunciation-counts");
    let readings = distinct_readings();
    let dense = |packed| packed_to_pinyin_keys(&[packed]).expect("dense");
    let stored = |store: &UserStore, token| {
        let count = store.user_pronunciation_count(token);
        let decoded = store
            .phrase(token)
            .map(|phrase| phrase.pronunciations().len() as u32);
        assert_eq!(count, decoded, "token {token:#x}");
        count
    };
    let token;
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("open");
        token = store
            .add_phrase_in(7, &"龘".into(), &dense(readings[0]), Some(1))
            .expect("add");
        assert_eq!(stored(&store, token), Some(1));
        store
            .add_phrase_in(7, &"龘".into(), &dense(readings[0]), Some(9))
            .expect("merge");
        assert_eq!(stored(&store, token), Some(1));
        for (index, &reading) in readings[1..255].iter().enumerate() {
            store
                .add_phrase_in(7, &"龘".into(), &dense(reading), Some(1))
                .expect("append");
            assert_eq!(stored(&store, token), Some(index as u32 + 2));
        }
        store
            .add_phrase_in(7, &"龘".into(), &dense(readings[255]), Some(1))
            .expect("wrap");
        assert_eq!(stored(&store, token), Some(0));
        store
            .add_phrase_in(7, &"龘".into(), &dense(readings[256]), Some(1))
            .expect("257th");
        assert_eq!(stored(&store, token), Some(1));
        store.mark_modified();
        store.save_reporting().expect("save");
        store.unload_user_library(7);
        assert_eq!(stored(&store, token), None);
        store.load_user_library(7);
        assert_eq!(stored(&store, token), Some(1));
    }
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("reopen");
    assert_eq!(stored(&store, token), Some(1));
    store.mask_out(0xffff_ffff, token).expect("mask");
    assert_eq!(stored(&store, token), None);
    let other = store
        .add_phrase_in(7, &"龖".into(), &dense(readings[0]), Some(1))
        .expect("new");
    assert_eq!(stored(&store, other), Some(1));
    assert!(store.remove_user_phrase(other).expect("remove"));
    assert_eq!(stored(&store, other), None);
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `phrase_index.cpp:261-268`, `pinyin.cpp:316` (unload drops the sub-index; load reads the saved chunk).
#[test]
fn reloading_the_user_library_keeps_only_the_saved_chunk() {
    let dir = tempdir("reload-user-library");
    let ni = PhoneticKey::from_pinyin("ni").expect("ni");
    let dense = |tone| packed_to_pinyin_keys(&[ni.with_tone(tone).to_packed()]).expect("dense");
    let readings = |store: &UserStore| {
        store
            .phrases()
            .iter()
            .map(|phrase| {
                phrase
                    .pronunciations()
                    .iter()
                    .map(|reading| reading.indexed())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"龘".into(),
            &dense(2),
            Some(20),
        )
        .expect("unsaved item");
    store.unload_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    assert!(readings(&store).is_empty());
    store.load_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    assert!(readings(&store).is_empty());
    store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"鱻".into(),
            &dense(2),
            Some(20),
        )
        .expect("item");
    store.mark_modified();
    store.save_reporting().expect("save");
    store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"鱻".into(),
            &dense(4),
            Some(30),
        )
        .expect("unsaved reading");
    assert_eq!(readings(&store), [vec![true, false]]);
    store.unload_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    assert!(readings(&store).is_empty());
    store.load_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    assert_eq!(readings(&store), [vec![true]]);
    let ni_key = || crate::input::syllable_key::SyllableKey::from_text("ni").expect("ni");
    store.unload_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    store.load_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    let reused = store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"鱺".into(),
            &dense(3),
            Some(20),
        )
        .expect("another phrase takes the dropped token");
    let found = store.lookup().lookup(&[ni_key()]);
    assert!(found.iter().any(|entry| entry.token() == reused));
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `phrase_index.cpp:261-268`, `pinyin.cpp:316` (the user pinyin index outlives the sub-index).
#[test]
fn library_transitions_keep_the_independent_index() {
    let dir = tempdir("library-transition-index");
    let ni = PhoneticKey::from_pinyin("ni").expect("ni");
    let dense = |tone| packed_to_pinyin_keys(&[ni.with_tone(tone).to_packed()]).expect("dense");
    let kept = |dir: &std::path::Path| {
        crate::dictionary::user::tests::test_session::load(
            dir,
            &originals(),
            &versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("load")
        .state
        .indexed
    };
    let readings = |store: &UserStore| {
        store
            .phrases()
            .iter()
            .map(|phrase| {
                phrase
                    .pronunciations()
                    .iter()
                    .map(|reading| reading.indexed())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"龘".into(),
            &dense(2),
            Some(20),
        )
        .expect("item");
    store.unload_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    assert!(readings(&store).is_empty());
    store.mark_modified();
    store
        .save_reporting()
        .expect("the index row is saved, the item's chunk is skipped");
    let indexed = kept(&dir);
    assert_eq!(indexed.len(), 1);
    store.load_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    assert!(readings(&store).is_empty());
    drop(store);
    assert_eq!(kept(&dir), indexed);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `074a2219 pinyin.cpp:929-932,1032-1035`, `zhuyin.cpp:562-565` (an unloaded library is skipped).
#[test]
fn a_save_skips_an_unloaded_user_library() {
    let dir = tempdir("save-unloaded-user-library");
    let ni = PhoneticKey::from_pinyin("ni").expect("ni");
    let dense = |tone| packed_to_pinyin_keys(&[ni.with_tone(tone).to_packed()]).expect("dense");
    let chunk = dir.join("user.bin");
    let mut store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open");
    let saved = store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"龘".into(),
            &dense(2),
            Some(20),
        )
        .expect("saved item");
    store.mark_modified();
    store.save_reporting().expect("save");
    let saved_chunk = std::fs::read(&chunk).expect("chunk");
    let unsaved = store
        .add_phrase_in(
            crate::dictionary::vocab::USER_DICTIONARY,
            &"鱻".into(),
            &dense(4),
            Some(30),
        )
        .expect("unsaved item");
    store.unload_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    store.mark_modified();
    store.save_reporting().expect("save while unloaded");
    assert_eq!(std::fs::read(&chunk).expect("chunk"), saved_chunk);
    assert!(
        !dir.join("user.bin.tmp").exists(),
        "nothing staged for the unloaded library"
    );
    store.load_user_library(crate::dictionary::vocab::USER_DICTIONARY);
    assert!(store.phrase(saved).is_some());
    assert!(store.phrase(unsaved).is_none());
    store.mark_modified();
    store.save_reporting().expect("save");
    assert_eq!(std::fs::read(&chunk).expect("chunk"), saved_chunk);
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `pinyin_parser2.cpp:114,146`, `zhuyin_parser2.cpp:95`, `chewing_enum.h:92-99` (tones 0 to 5).
#[test]
fn every_pin_producible_key_decodes_and_renders() {
    use crate::input::syllable_key::{SYLLABLE_KEY_COUNT, SyllableKey};
    for index in 0..SYLLABLE_KEY_COUNT {
        let syllable = SyllableKey::from_index(index).expect("index");
        let chewing = PhoneticKey::from_pinyin(syllable.text()).expect("content row");
        for tone in 0..=5 {
            let packed = chewing.with_tone(tone).to_packed();
            let ids = packed_to_pinyin_keys(&[packed])
                .unwrap_or_else(|| panic!("{} tone {tone} dropped", syllable.text()));
            assert_eq!(ids, [phrase::toned_key(index, tone).expect("toned")]);
            assert_eq!(pinyin_keys_to_packed(&ids), Some(vec![packed]));
        }
    }
    for (spelling, tone) in [("eng", 0), ("eng", 5), ("nun", 1), ("den", 4)] {
        let packed = PhoneticKey::from_pinyin(spelling)
            .expect("content row")
            .with_tone(tone)
            .to_packed();
        let ids = packed_to_pinyin_keys(&[packed]).expect("decoded");
        assert_eq!(phrase::key_tone(ids[0]), tone);
        assert_eq!(
            SyllableKey::from_index(phrase::key_syllable(ids[0])).map(SyllableKey::text),
            Some(spelling)
        );
    }
}

/// Basis: Rust contract (a word no parser writes decodes to no key, without a panic).
#[test]
fn foreign_packed_words_decode_to_none_without_panic() {
    let invalid = PhoneticKey::new(31, 3, 31, 0).to_packed();
    for packed in [0_u16, invalid, 0xffff, 0x8000] {
        assert_eq!(packed_to_pinyin_keys(&[packed]), None, "{packed:#06x}");
    }
    let ni = PhoneticKey::from_pinyin("ni").expect("ni");
    assert_eq!(packed_to_pinyin_keys(&[ni.with_tone(6).to_packed()]), None);
}

/// 256 or more distinct toned one-syllable readings, as packed words.
fn distinct_readings() -> Vec<u16> {
    let mut readings: Vec<u16> = Vec::new();
    for initial in [
        "b", "p", "m", "f", "d", "t", "n", "l", "g", "k", "h", "j", "q", "x", "zh", "ch", "sh",
        "r", "z", "c", "s", "y", "w", "",
    ] {
        for final_ in [
            "a", "o", "e", "ai", "ei", "ao", "ou", "an", "en", "ang", "eng", "i", "u", "ia", "ie",
            "iao", "iu", "ian", "in", "iang", "ing", "ua", "uo", "uai", "ui", "uan", "un", "uang",
            "ong",
        ] {
            let Some(key) = PhoneticKey::from_pinyin(&format!("{initial}{final_}")) else {
                continue;
            };
            for tone in 1..=4 {
                let packed = key.with_tone(tone).to_packed();
                if packed_to_pinyin_keys(&[packed]).is_some() && !readings.contains(&packed) {
                    readings.push(packed);
                }
            }
        }
    }
    assert!(readings.len() >= 258, "need 258 distinct readings");
    readings
}

/// Basis: `phrase_index.cpp:28,88,203-204,228` (`guint8` reading count: the 256th wraps to 0).
#[test]
fn a_256th_system_reading_wraps_the_count_to_an_item_without_readings() {
    let dir = tempdir("import-256th-system-reading");
    let readings = distinct_readings();
    let dense = |packed| packed_to_pinyin_keys(&[packed]).expect("dense");
    let readings_of = |store: &UserStore, token| {
        store
            .phrase(token)
            .expect("present")
            .pronunciations()
            .iter()
            .map(|pronunciation| pronunciation.count())
            .collect::<Vec<_>>()
    };
    let token;
    let unigram;
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("open");
        token = store
            .add_system_phrase_in(1, None, &"拟".into(), &dense(readings[0]), Some(5))
            .expect("append");
        for &packed in &readings[1..255] {
            store
                .add_system_phrase_in(1, Some(token), &"拟".into(), &dense(packed), Some(5))
                .expect("reading within the 255 limit");
        }
        assert_eq!(store.user_pronunciation_count(token), Some(255));
        unigram = store.unigram_delta(token);
        assert_eq!(unigram, 15);
        store
            .add_system_phrase_in(1, Some(token), &"拟".into(), &dense(readings[255]), Some(5))
            .expect("the 256th reading is accepted");
        assert_eq!(
            store.with_effective_system_item(token, |item| item.prons.len()),
            Some(0)
        );
        assert!(readings_of(&store, token).is_empty());
        assert_eq!(store.unigram_delta(token), unigram);
        store.mark_modified();
        store.save_reporting().expect("save");
    }
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("reopen");
        assert!(readings_of(&store, token).is_empty());
        assert_eq!(store.unigram_delta(token), unigram);
        store
            .add_system_phrase_in(1, Some(token), &"拟".into(), &dense(readings[256]), Some(9))
            .expect("the 257th reading");
        assert_eq!(readings_of(&store, token), [9]);
        assert_eq!(
            store.with_effective_system_item(token, |item| item.prons.clone()),
            Some(vec![(vec![readings[256]], 9)])
        );
        store.mark_modified();
        store.save_reporting().expect("save");
    }
    let store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("reopen");
    assert_eq!(readings_of(&store, token), [9]);
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `phrase_index.cpp:28,88,203-204,228`, over a shipped item saved as a MODIFY.
#[test]
fn a_256th_reading_wraps_an_original_system_item_through_save_and_reopen() {
    let dir = tempdir("import-256th-original-reading");
    let token = 0x0100_0001;
    let original = PhoneticKey::new(23, 0, 1, 0).to_packed();
    let readings: Vec<u16> = distinct_readings()
        .into_iter()
        .filter(|&packed| packed != original)
        .collect();
    let dense = |packed| packed_to_pinyin_keys(&[packed]).expect("dense");
    let prons_of = |store: &UserStore| {
        store
            .with_effective_system_item(token, |item| item.prons.clone())
            .expect("live item")
    };
    let unigram_of =
        |store: &UserStore| store.system_item_override(token).expect("present").unigram;
    let unigram;
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("open");
        for &packed in &readings[..254] {
            store
                .add_system_phrase_in(1, Some(token), &"你".into(), &dense(packed), Some(5))
                .expect("reading within the 255 limit");
        }
        assert_eq!(prons_of(&store).len(), 255);
        unigram = unigram_of(&store);
        store
            .add_system_phrase_in(1, Some(token), &"你".into(), &dense(readings[254]), Some(5))
            .expect("the 256th reading is accepted");
        assert!(prons_of(&store).is_empty());
        assert_eq!(unigram_of(&store), unigram);
        store.mark_modified();
        store.save_reporting().expect("a wrapped original saves");
    }
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("reopen");
        assert!(prons_of(&store).is_empty());
        assert_eq!(unigram_of(&store), unigram);
        store
            .add_system_phrase_in(1, Some(token), &"你".into(), &dense(readings[255]), Some(9))
            .expect("the 257th reading");
        assert_eq!(prons_of(&store), [(vec![readings[255]], 9)]);
        store.mark_modified();
        store.save_reporting().expect("save");
    }
    let store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("reopen");
    assert_eq!(prons_of(&store), [(vec![readings[255]], 9)]);
    assert_eq!(unigram_of(&store), unigram);
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `phrase_index.cpp:56-143` (an appended item trains and imports from its own counts).
#[test]
fn appended_system_readings_keep_absolute_training_counts() {
    use crate::dictionary::model::UserModel;
    let dir = tempdir("live-appended-readings");
    let ni = PhoneticKey::from_pinyin("ni").expect("ni");
    let keys = packed_to_pinyin_keys(&[ni.to_packed()]).expect("dense");
    let base = originals();
    let token;
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            base.fixture_copy(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("open");
        token = store
            .add_system_phrase_in(1, None, &"拟".into(), &keys, Some(5))
            .expect("append");
        UserModel::observe_with_keys(
            &mut store,
            None,
            &token,
            &mut crate::dictionary::model::lent([vec![ni]]),
        )
        .expect("train appended");
        assert_eq!(
            store.with_effective_system_item(token, |item| item.prons[0].1),
            Some(74)
        );
        store
            .add_system_phrase_in(1, Some(token), &"拟".into(), &keys, Some(7))
            .expect("reimport");
        assert_eq!(
            store.with_effective_system_item(token, |item| item.prons[0].1),
            Some(81)
        );
        assert_eq!(
            store.phrase(token).expect("present").pronunciations()[0].count(),
            81
        );
        store.save_reporting().expect("save");
    }
    let store = crate::dictionary::user::tests::test_session::open(
        &dir,
        base,
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("reopen");
    assert_eq!(
        store.with_effective_system_item(token, |item| item.prons[0].1),
        Some(81)
    );
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// Basis: `pinyin.cpp:563-604` (an append past the mapped offset table takes a second reading).
#[test]
fn mapped_system_append_accepts_second_reading_after_save_and_reopen() {
    use crate::dictionary::data::phrase_library::PhraseLibrary;
    use crate::dictionary::data::phrase_library::build_chunk;

    let dir = tempdir("mapped-append-second-reading");
    let shipped_dir = tempdir("mapped-append-shipped");
    let path = shipped_dir.join("gb_char.bin");
    let shipped = ChunkItem {
        phrase: vec![0x4f60],
        unigram: 100,
        prons: vec![(
            vec![PhoneticKey::from_pinyin("ni").expect("ni").to_packed()],
            100,
        )],
    };
    std::fs::write(&path, build_chunk(&[(1, &shipped)]).expect("chunk")).expect("write");
    let originals = || {
        SystemOriginals::from(crate::dictionary::user::LibraryTable::from([(
            1_u8,
            SystemLibrary::from_library(PhraseLibrary::open(&path).expect("map")),
        )]))
    };
    let first = packed_to_pinyin_keys(&[PhoneticKey::from_pinyin("ni").unwrap().to_packed()])
        .expect("first reading");
    let second = packed_to_pinyin_keys(&[PhoneticKey::from_pinyin("ni")
        .unwrap()
        .with_tone(2)
        .to_packed()])
    .expect("second reading");
    let token;
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("open");
        token = store
            .add_system_phrase_in(1, None, &"拟".into(), &first, Some(5))
            .expect("append");
        assert_eq!(token & 0x00ff_ffff, 2, "beyond mapped offset table");
        assert_eq!(store.phrase(token).unwrap().pronunciations().len(), 1);
        assert_eq!(
            store
                .add_system_phrase_in(1, Some(token), &"拟".into(), &second, Some(7))
                .expect("second import"),
            token
        );
        assert_eq!(store.phrase(token).unwrap().pronunciations().len(), 2);
        store.mark_modified();
        store.save_reporting().expect("save");
    }
    let store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("reopen");
    assert_eq!(store.phrase(token).unwrap().pronunciations().len(), 2);
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
    std::fs::remove_dir_all(shipped_dir).expect("cleanup shipped");
}

/// Basis: `074a2219 phrase_index.cpp:150-178` (a unigram write goes in place, into the
/// record an aliased offset shares) and `:477-484` (the replay stops at the alias's MODIFY,
/// whose old item no longer matches).
#[test]
fn aliased_offsets_share_their_writes_through_save_and_reopen() {
    use crate::dictionary::data::chunk_format::chunk_checksum;
    use crate::dictionary::data::phrase_library::PhraseLibrary;
    use crate::dictionary::data::phrase_library::build_chunk;
    use crate::dictionary::data::user_files::{LogRecord, load_chunk_payload, log_records};

    let dir = tempdir("aliased-offset");
    let shipped_dir = tempdir("aliased-offset-shipped");
    let path = shipped_dir.join("gb_char.bin");
    let item = |code: u32, pinyin: &str, unigram: u32| ChunkItem {
        phrase: vec![code],
        unigram,
        prons: vec![(
            vec![PhoneticKey::from_pinyin(pinyin).expect("key").to_packed()],
            unigram,
        )],
    };
    let mut chunk = build_chunk(&[
        (1, &item(0x4f60, "ni", 100)),
        (2, &item(0x597d, "hao", 50)),
        (3, &item(0x6211, "wo", 70)),
    ])
    .expect("chunk");
    // Slot `s`'s offset word is at `8 + 17 + 4 * s`; the checksum is resealed.
    let word = |slot: usize| 8 + 17 + 4 * slot;
    let first: [u8; 4] = chunk[word(1)..word(1) + 4].try_into().unwrap();
    chunk[word(2)..word(2) + 4].copy_from_slice(&first);
    let checksum = chunk_checksum(&chunk[8..]).to_le_bytes();
    chunk[4..8].copy_from_slice(&checksum);
    std::fs::write(&path, &chunk).expect("write");
    let originals = || {
        SystemOriginals::from(crate::dictionary::user::LibraryTable::from([(
            1_u8,
            SystemLibrary::from_library(PhraseLibrary::open(&path).expect("map")),
        )]))
    };
    let (a, b, c) = (0x0100_0001, 0x0100_0002, 0x0100_0003);
    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("open");
        assert_eq!(
            (
                store.system_unigram(a),
                store.system_unigram(b),
                store.system_unigram(c)
            ),
            (Some(100), Some(100), Some(70))
        );
        assert!(store.add_system_unigram_frequency(a, 5));
        assert_eq!(
            (
                store.system_unigram(a),
                store.system_unigram(b),
                store.system_unigram(c)
            ),
            (Some(105), Some(105), Some(70))
        );
        // Every write reaches both slots of the shared record.
        assert!(store.add_system_unigram_frequency(a, 3));
        assert!(store.add_system_unigram_frequency(b, 2));
        assert_eq!(
            (store.system_unigram(a), store.system_unigram(b)),
            (Some(110), Some(110))
        );
        assert!(store.add_system_unigram_frequency(c, 7));
        assert_eq!(store.system_unigram(c), Some(77));
        store.mark_modified();
        store.save_reporting().expect("save");
    }
    let payload = load_chunk_payload(&dir.join("gb_char.dbin")).expect("journal");
    let records: Vec<LogRecord<Vec<u8>>> = log_records(&payload)
        .map(|record| record.expect("record").into_owned())
        .collect();
    assert_eq!(records.len(), 4, "{records:?}");
    let LogRecord::ModifyHeader {
        old_total,
        new_total,
    } = &records[0]
    else {
        panic!("{:?}", records[0]);
    };
    assert_eq!((*old_total, *new_total), (220, 297));
    let modify = |record: &LogRecord<Vec<u8>>| match record {
        LogRecord::Modify {
            token,
            old_item,
            new_item,
        } => (*token, old_item.clone(), new_item.clone()),
        other @ (LogRecord::Add { .. }
        | LogRecord::Remove { .. }
        | LogRecord::ModifyHeader { .. }) => panic!("{other:?}"),
    };
    let (token_a, old_a, new_a) = modify(&records[1]);
    let (token_b, old_b, new_b) = modify(&records[2]);
    let (token_c, old_c, new_c) = modify(&records[3]);
    assert_eq!((token_a, token_b, token_c), (1, 2, 3));
    assert_eq!(u32::from_le_bytes(old_a[2..6].try_into().unwrap()), 100);
    assert_eq!(u32::from_le_bytes(new_a[2..6].try_into().unwrap()), 110);
    assert_eq!(u32::from_le_bytes(old_b[2..6].try_into().unwrap()), 100);
    assert_eq!(u32::from_le_bytes(new_b[2..6].try_into().unwrap()), 110);
    assert_eq!(u32::from_le_bytes(old_c[2..6].try_into().unwrap()), 70);
    assert_eq!(u32::from_le_bytes(new_c[2..6].try_into().unwrap()), 77);
    let store = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("reopen");
    assert_eq!(
        (
            store.system_unigram(a),
            store.system_unigram(b),
            store.system_unigram(c)
        ),
        (Some(110), Some(110), Some(70))
    );
    drop(store);
    std::fs::remove_dir_all(dir).expect("cleanup");
    std::fs::remove_dir_all(shipped_dir).expect("cleanup shipped");
}

/// Basis: `docs/design/dictionary.md#training-and-edits` (training and import persist; `m_modified` gates the save).
#[test]
fn train_save_reopen_carries_the_learning() {
    let dir = tempdir("cycle");
    let keys = [
        u16::try_from(
            crate::input::syllable_key::SyllableKey::from_text("ni")
                .expect("frozen syllable")
                .index(),
        )
        .expect("id fits u16"),
        u16::try_from(
            crate::input::syllable_key::SyllableKey::from_text("hao")
                .expect("frozen syllable")
                .index(),
        )
        .expect("id fits u16"),
    ];

    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("open");
        assert_eq!(store.bigram_count(1, 0x0100_0001).expect("count"), 0);

        store.save_reporting().expect("save gate");
        store.observe_selection(1, 0x0100_0001).expect("train");
        store.save_reporting().expect("save");
        store.save_reporting().expect("second save is a no-op");

        let token = store
            .add_phrase(&"你好".into(), &keys[..], None)
            .expect("add phrase");
        assert_eq!(token & 0x0F00_0000, 0x0700_0000);
        store.save_reporting().expect("gate holds");
        store.mark_modified();
        store.save_reporting().expect("save 2");
    }

    assert!(dir.join("user.conf").exists());
    assert!(
        !dir.join(format!(
            "user_store.{}",
            crate::__internal::DEFAULT_STORE_EXT
        ))
        .exists()
    );

    {
        let store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("reopen");
        assert_eq!(store.bigram_count(1, 0x0100_0001).expect("count"), 69);
        assert_eq!(store.bigram_total(1).expect("total"), 69);
        assert_eq!(store.system_unigram(0x0100_0001), Some(100 + 69 * 7));

        let token = store
            .token_for_phrase("你好")
            .expect("token")
            .expect("present");
        let phrase = store.phrase(token).expect("row");
        assert_eq!(phrase.phrase_text().unwrap(), "你好");
        let pron = &phrase.pronunciations()[0];
        assert_eq!(pron.count(), crate::dictionary::user::DEFAULT_PHRASE_COUNT);
        assert_eq!(
            store.unigram_delta(token),
            crate::dictionary::user::DEFAULT_PHRASE_COUNT
                * crate::dictionary::user::ADD_PHRASE_UNIGRAM_FACTOR
        );

        assert_eq!(
            store.bigram_row(1).expect("row"),
            Some(crate::dictionary::single_gram::encode_single_gram(
                69,
                &[(0x0100_0001, 69)]
            ))
        );
        let state = export_state(&store, &originals()).expect("export");
        let overrides = state.system_overrides.get(&1).expect("overrides");
        let modified = overrides
            .get(&(0x0100_0001 & crate::dictionary::vocab::PHRASE_MASK))
            .and_then(Option::as_ref)
            .expect("modified item");
        assert_eq!(modified.unigram, 100 + 69 * 7);
    }

    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: frozen pin observations #784 and #785 (masks keep keys and the KC/tkrzw mask tails).
#[test]
fn masked_and_removed_phrases_preserve_raw_index_records() {
    use crate::dictionary::store::RawReadStore;

    let dir = tempdir("index-keys");
    let id = |text: &str| {
        u16::try_from(
            crate::input::syllable_key::SyllableKey::from_text(text)
                .expect("frozen syllable")
                .index(),
        )
        .expect("id fits u16")
    };
    let ucs4 = |text: &str| -> Vec<u8> {
        text.chars()
            .flat_map(|c| u32::from(c).to_le_bytes())
            .collect()
    };
    let phrase_rows = || {
        let store = DefaultStore::open_user_index(
            &dir.join(crate::dictionary::data::user_files::UserDbm::PhraseIndex.file_name()),
        )
        .expect("opens");
        let mut rows = BTreeMap::new();
        store
            .range_raw(
                std::ops::Bound::Unbounded,
                std::ops::Bound::Unbounded,
                |k, v| {
                    rows.insert(k.to_vec(), v.to_vec());
                    Ok(())
                },
            )
            .expect("walk");
        rows
    };
    let removed = {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("open");
        let masked = store
            .add_phrase(&"你好".into(), &[id("ni"), id("hao")][..], None)
            .expect("add");
        let removed = store
            .add_phrase(&"我们".into(), &[id("wo"), id("men")][..], None)
            .expect("add");
        store.mark_modified();
        store.save_reporting().expect("save");
        store.mask_out(0xffff_ffff, masked).expect("mask");
        assert!(store.remove_user_phrase(removed).expect("remove"));
        store
            .add_phrase(&"他".into(), &[id("ta")][..], None)
            .expect("add");
        store.mark_modified();
        store.save_reporting().expect("save after");
        removed
    };
    let rows = phrase_rows();
    for text in ["你", "你好", "我", "我们"] {
        // Raw UCS-4 walk: 我, 我们, 你, 你好. KC/tkrzw carry
        // 我们's post-mask token through the empty 你 prefix marker.
        // Removing 我们 later edits that record alone.
        let expected = if !cfg!(feature = "bdb") && text == "你" {
            removed.to_le_bytes().to_vec()
        } else {
            Vec::new()
        };
        assert_eq!(rows.get(&ucs4(text)), Some(&expected), "{text}");
    }
    assert!(rows.get(&ucs4("他")).is_some_and(|value| value.len() == 4));
    let pinyin_keys = crate::dictionary::user::tests::test_session::load_profile(
        &dir,
        &originals(),
        &versions(),
        DictionaryLaw::Pinyin,
    )
    .index
    .keys();
    assert_eq!(pinyin_keys.len(), 2 * 2 * 2 + 2, "{pinyin_keys:?}");

    {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("reopen");
        store.mark_modified();
        store.save_reporting().expect("save again");
    }
    assert_eq!(phrase_rows(), rows);
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: frozen pin observation #1198 (stored words survive as written, zero and non-scalar words included).
#[test]
fn loaded_words_survive_lookup_and_native_save() {
    let dir = tempdir("stored-words-1198");
    let mut state = UserState::default();
    for library in [5, 6, 7] {
        for (slot, middle) in (1..).zip([0x4e01, 0, 0xd800, 0x110000]) {
            state.libraries.get_or_default(library).unwrap().insert(
                slot,
                ChunkItem {
                    phrase: vec![0x7532, middle, 0x4e59],
                    unigram: 100,
                    prons: vec![(vec![0x1084; 3], 10)],
                },
            );
        }
    }
    let state = state.index_every_reading();
    crate::dictionary::user::tests::test_session::save_state(
        &dir,
        &state,
        &originals(),
        &versions(),
        1,
    )
    .expect("native fixture");
    for _ in 0..2 {
        let mut store = crate::dictionary::user::tests::test_session::open(
            &dir,
            originals(),
            versions(),
            DictionaryLaw::Pinyin,
        )
        .expect("load");
        for (&library, items) in &state.libraries {
            for (&slot, expected) in items {
                let token = crate::dictionary::vocab::phrase_index_make_token(library, slot);
                let phrase = store.phrase(token).expect("retained item");
                assert_eq!(phrase.words(), expected.phrase);
                assert_eq!(phrase.pronunciations()[0].count(), 10);
                assert_eq!(store.unigram_delta(token), 100);
                let text = phrase.phrase_text().expect("outward text");
                assert_eq!(text.phrase_length(), 3);
                let outward = expected
                    .phrase
                    .iter()
                    .copied()
                    .take_while(|&word| word != 0)
                    .collect::<Vec<_>>();
                assert_eq!(text.outward_words().collect::<Vec<_>>(), outward);
                if expected.phrase[1] == 0 {
                    let scalar = crate::dictionary::ucs4::PhraseText::from("甲\0乙");
                    assert_eq!(scalar.stored_words(), Some(expected.phrase.as_slice()));
                    assert_eq!(scalar.phrase_length(), 3);
                    assert_eq!(scalar, text);
                }
            }
        }
        store.mark_modified();
        store.save_reporting().expect("save");
    }
    std::fs::remove_dir_all(dir).expect("cleanup");
}

/// The open counter `user.conf` records, as the next init reads it.
fn recorded_counter(dir: &Path) -> Option<i32> {
    Some(
        crate::dictionary::data::user_files::UserTableInfo::load_path(&dir.join("user.conf"))
            .ok()?
            .open_counter,
    )
}

/// Basis: `pinyin.cpp:185-187,1143,1194-1200`, `zhuyin.cpp:126-176,695,741-757` (#578).
#[test]
fn a_pinyin_open_after_a_zhuyin_open_keeps_libpinyins_law() {
    let dir = tempdir("zhuyin-then-pinyin");
    let mut zhuyin = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Zhuyin,
    )
    .expect("open zhuyin");
    assert_eq!(recorded_counter(&dir), None);
    let mut pinyin = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open pinyin");
    assert_eq!(recorded_counter(&dir), Some(1));

    zhuyin
        .observe_selection(1, 0x0100_0001)
        .expect("train zhuyin");
    assert_eq!(pinyin.bigram_count(1, 0x0100_0001).expect("count"), 0);
    zhuyin.save_reporting().expect("save zhuyin");
    assert_eq!(recorded_counter(&dir), Some(0));
    pinyin
        .observe_selection(1, 0x0100_0001)
        .expect("train pinyin");
    pinyin.save_reporting().expect("save pinyin");
    assert_eq!(recorded_counter(&dir), Some(1));

    drop(pinyin);
    assert_eq!(recorded_counter(&dir), Some(0));
    drop(zhuyin);
    assert_eq!(recorded_counter(&dir), Some(0));
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

/// Basis: `pinyin.cpp:185-187,1143,1194-1200`, `zhuyin.cpp:126-176,695,741-757`, in the other order.
#[test]
fn a_zhuyin_open_after_a_pinyin_open_keeps_libzhuyins_law() {
    let dir = tempdir("pinyin-then-zhuyin");
    let mut pinyin = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Pinyin,
    )
    .expect("open pinyin");
    assert_eq!(recorded_counter(&dir), Some(1));
    let mut zhuyin = crate::dictionary::user::tests::test_session::open(
        &dir,
        originals(),
        versions(),
        DictionaryLaw::Zhuyin,
    )
    .expect("open zhuyin");
    assert_eq!(recorded_counter(&dir), Some(1));

    pinyin
        .observe_selection(1, 0x0100_0001)
        .expect("train pinyin");
    assert_eq!(zhuyin.bigram_count(1, 0x0100_0001).expect("count"), 0);
    zhuyin
        .observe_selection(1, 0x0100_0001)
        .expect("train zhuyin");
    pinyin.save_reporting().expect("save pinyin");
    assert_eq!(recorded_counter(&dir), Some(1));
    zhuyin.save_reporting().expect("save zhuyin");
    assert_eq!(recorded_counter(&dir), Some(0));

    drop(zhuyin);
    assert_eq!(recorded_counter(&dir), Some(0));
    drop(pinyin);
    assert_eq!(recorded_counter(&dir), Some(0));
    std::fs::remove_dir_all(&dir).expect("cleanup");
}

mod mapped_replay;
mod replayed_readings;
mod unloaded;

/// Basis: `074a2219 pinyin.cpp:563-582`, `phrase_index.cpp:208-235` (the import rewrites a copy at the end).
#[test]
fn an_imported_reading_leaves_an_aliased_slot_its_old_count() {
    use crate::dictionary::data::chunk_format::build_memory_chunk;
    use crate::dictionary::data::phrase_library::{ChunkItem, build_chunk};
    use crate::dictionary::user::native_fixture::{
        TempUserDir, set_phrase_table_row, system_dir, write_user_conf,
    };

    let user = TempUserDir::new("user-file-aliased-slots");
    write_user_conf(&user.path, &system_dir());
    let ce4 = crate::input::parser::PhoneticKey::from_pinyin("ce")
        .expect("ce")
        .with_tone(4)
        .to_packed();
    let item = || ChunkItem {
        phrase: "测测".chars().map(u32::from).collect(),
        unigram: 15,
        prons: vec![(vec![ce4, ce4], 5)],
    };
    let chunk = build_chunk(&[(1, &item()), (2, &item())]).expect("two-item user chunk");
    let mut payload = chunk[8..].to_vec();
    let offsets_start = u32::from_le_bytes(payload[4..8].try_into().expect("offset header"));
    let slot_one = offsets_start as usize + 4;
    payload.copy_within(slot_one..slot_one + 4, slot_one + 4);
    std::fs::write(
        user.path.join("user.bin"),
        build_memory_chunk(&payload).expect("frame"),
    )
    .expect("write user.bin");
    set_phrase_table_row(&user.path, "测测", &[0x0700_0001]);

    let mut store = crate::dictionary::user::tests::test_session::open_w3(&user.path);
    store
        .add_phrase_in(
            7,
            &"测测".into(),
            &crate::dictionary::user::tests::test_session::native_keys("ce4'ce4"),
            Some(7),
        )
        .unwrap();
    assert_eq!(
        crate::dictionary::user::tests::test_session::native_exports(&store, 7)
            .into_iter()
            .map(|(_, reading, count)| (reading, count))
            .collect::<Vec<_>>(),
        [("ce4'ce4".to_owned(), 12), ("ce4'ce4".to_owned(), 5)]
    );
    store.compact_libraries();
}

/// Basis: register "Stored gram partitions: training" (an unsorted start gram trains).
#[test]
fn training_over_an_unsorted_start_gram_answers_true() {
    let user = tempfile::tempdir().unwrap();
    let system = crate::dictionary::user::native_fixture::system_dir();
    let ni = crate::dictionary::user::tests::test_session::native_tokens(&system, "你")[0];
    let hao = crate::dictionary::user::tests::test_session::native_tokens(&system, "好")[0];
    let items = [
        (ni - 4, 1),
        (ni - 3, 1),
        (ni - 2, 1),
        (ni + 1, 1),
        (ni - 1, 1),
    ];
    crate::dictionary::user::native_fixture::plant_bigram(
        user.path(),
        &[(
            1_u32.to_le_bytes().to_vec(),
            crate::dictionary::user::native_fixture::gram_bytes(5, &items),
        )],
    );
    let mut store = crate::dictionary::user::tests::test_session::open_w3(user.path());
    store.observe_selection(1, ni).unwrap();
    store.observe_selection(ni, hao).unwrap();
}

/// Basis: `phrase_index.cpp:677-715`, `pinyin.cpp:2609-2639` (mask and reload restore the shipped items).
#[test]
fn masking_system_imports_restores_originals_and_removes_appended_items() {
    use crate::dictionary::user::tests::test_session::{
        native_exports, native_keys, native_tokens, open_w3,
    };
    let user = tempfile::tempdir().unwrap();
    let mut store = open_w3(user.path());
    let original = native_exports(&store, 1);
    assert!(!original.is_empty());
    let token = native_tokens(
        &crate::dictionary::user::native_fixture::system_dir(),
        &original[0].0,
    )
    .into_iter()
    .find(|token| token >> 24 == 1)
    .unwrap();
    store
        .add_system_phrase_in(
            1,
            Some(token),
            &original[0].0.as_str().into(),
            &native_keys(&original[0].1),
            Some(5),
        )
        .unwrap();
    store
        .add_system_phrase_in(1, None, &"你你你".into(), &native_keys("ni'ni'ni"), Some(5))
        .unwrap();
    store.compact_libraries();
    store.mark_modified();
    let modified = native_exports(&store, 1);
    assert_ne!(modified, original);
    assert!(modified.iter().any(|row| row.0 == "你你你"));
    store.mask_out(0, 0).unwrap();
    let system = crate::dictionary::user::native_fixture::system_dir();
    let conf = crate::dictionary::data::TableConf::load_from_dir(&system).unwrap();
    let libraries = conf
        .default_row_steps(Some(user.path()))
        .into_iter()
        .filter_map(|(index, step)| {
            let crate::dictionary::data::DefaultRowStep::System { file, .. } = step else {
                return None;
            };
            let path = system.join(file.as_ref());
            Some((
                index,
                crate::dictionary::user::SystemLibrary::from_library(
                    crate::dictionary::data::phrase_library::PhraseLibrary::open(&path).unwrap(),
                ),
            ))
        })
        .collect();
    let baselines =
        crate::dictionary::user::SystemOriginals::new(libraries, store.originals.layout().clone());
    store.reload_system_libraries(baselines, 0, 0);
    store.compact_libraries();

    assert_eq!(native_exports(&store, 1), original);
    store.mark_modified();
    store.save_reporting().unwrap();
    drop(store);
    assert_eq!(native_exports(&open_w3(user.path()), 1), original);
}

/// Basis: `074a2219 pinyin.cpp:2609-2639` (no sub-index refuses the unigram; the bigram stays).
#[test]
fn choosing_a_predicted_word_of_an_unloaded_library_keeps_its_bigram() {
    let user = tempfile::tempdir().unwrap();
    let system = crate::dictionary::user::native_fixture::system_dir();
    let (tables, libraries) =
        crate::dictionary::data::dict_tests::open_dictionary_parts(&system).unwrap();
    let dict = tables.read(&libraries);
    let ni_key = crate::input::syllable_key::SyllableKey::from_text("ni").unwrap();
    let gbk = dict
        .lookup(&[ni_key])
        .into_iter()
        .find(|row| row.token() >> 24 == 2)
        .unwrap()
        .token();
    let ni = dict.tokens_for_text("你").unwrap()[0];
    let mut store = crate::dictionary::user::tests::test_session::open_w3(user.path());
    seed_bigram(&mut store, ni, &[(gbk, 10)]);
    store.reset_system_library(2);
    let total = store.unigram_total();
    let before = store.bigram_count(ni, gbk).unwrap();
    store.observe_predicted(ni, gbk).unwrap();
    assert_eq!(store.bigram_count(ni, gbk).unwrap(), before + 69);
    assert_eq!(store.unigram_total(), total);
}
