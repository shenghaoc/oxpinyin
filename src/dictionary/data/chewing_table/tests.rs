use super::*;

use crate::dictionary::store::{DefaultStore, WriteStore as _};

// Rust prefix_upper_bound returns the first byte string beyond the prefix range.
#[test]
fn prefix_upper_bound_is_the_next_sibling() {
    assert_eq!(prefix_upper_bound(&[1, 2]), Some(vec![1, 3]));
    assert_eq!(prefix_upper_bound(&[1, 0xFF]), Some(vec![2]));
    assert_eq!(prefix_upper_bound(&[0xFF, 0xFF]), None);
    assert_eq!(prefix_upper_bound(&[]), None);
}

// Rust prefix_keys_match requires enough stored syllables for the query.
#[test]
fn prefix_filter_checks_the_stored_length() {
    let ni = ChewingKey::from_pinyin("ni").unwrap();
    let hao = ChewingKey::from_pinyin("hao").unwrap();
    for (query, stored, expected) in [(&[ni][..], &[ni, hao][..], true), (&[ni, ni], &[ni], false)]
    {
        assert_eq!(prefix_keys_match(query, stored.iter().copied()), expected);
    }
}

// 074a2219 chewing_large_table2.h:145-150 visits matching records in row order.
#[test]
fn search_keeps_matching_tokens_in_stored_order() {
    let ba = ChewingKey::from_pinyin("ba").unwrap().with_tone(1);
    let ni = ChewingKey::from_pinyin("ni").unwrap();
    let hao = ChewingKey::from_pinyin("hao").unwrap();
    let dbm = DefaultStore::create_in_memory().unwrap();
    let mut value = Vec::new();
    for (token, tone) in [(9, 3), (7, 1), (3, 0), (7, 1)] {
        let mut record = crate::dictionary::data::row_format::pinyin_index::encode_item(
            token,
            &[ba.with_tone(tone)],
        );
        record[6..].fill(0xff);
        value.extend(record);
    }
    dbm.set_raw(&index_key(&[ba]), &value).unwrap();
    dbm.set_raw(&index_key(&[ni]), &[]).unwrap();
    let table = ChewingTable::new(DefaultDbm::new(dbm));
    for (query, expected) in [
        (&[ba][..], &[7, 3, 7][..]),
        (&[ni], &[]),
        (&[hao], &[]),
        (&[], &[]),
    ] {
        assert_eq!(table.search(query).unwrap(), expected);
    }
}

// 074a2219 pinyin_phrase3.h:108-144 permits any final for an initial-only syllable.
#[test]
fn an_incomplete_query_uses_the_initial_only_key_and_filters_by_the_query() {
    let dbm = DefaultStore::create_in_memory().unwrap();
    let ba = ChewingKey::from_pinyin("ba").unwrap();
    let bo = ChewingKey::from_pinyin("bo").unwrap();
    let b = ChewingKey::new(ba.initial, 0, 0, 0);
    dbm.set_raw(
        &encode_incomplete_key(&[b]),
        &encode_items(&[
            PinyinIndexItem {
                token: 0x0100_0001,
                keys: vec![ba.with_tone(1)],
            },
            PinyinIndexItem {
                token: 0x0100_0002,
                keys: vec![bo.with_tone(2)],
            },
        ]),
    )
    .unwrap();
    let table = ChewingTable::new(DefaultDbm::new(dbm));

    let items = table.search(&[b]).unwrap();
    assert_eq!(items.len(), 2);

    let items = table.search(&[ba]).unwrap();
    assert!(items.is_empty());
}

// 074a2219 pinyin_phrase3.h:108-144 compares each complete syllable in a mixed query.
#[test]
fn a_mixed_query_filters_the_complete_syllables_inside_the_incomplete_space() {
    let dbm = DefaultStore::create_in_memory().unwrap();
    let ni = ChewingKey::from_pinyin("ni").unwrap();
    let na = ChewingKey::from_pinyin("na").unwrap();
    let hao = ChewingKey::from_pinyin("hao").unwrap();
    let h = ChewingKey::new(hao.initial, 0, 0, 0);
    let n = ChewingKey::new(ni.initial, 0, 0, 0);
    dbm.set_raw(
        &encode_incomplete_key(&[n, h]),
        &encode_items(&[
            PinyinIndexItem {
                token: 0x0100_0099,
                keys: vec![ni.with_tone(3), hao.with_tone(3)],
            },
            PinyinIndexItem {
                token: 0x0100_0098,
                keys: vec![na.with_tone(4), hao.with_tone(3)],
            },
        ]),
    )
    .unwrap();
    let table = ChewingTable::new(DefaultDbm::new(dbm));
    let items = table.search(&[ni, h]).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0], 0x0100_0099);
}

// 074a2219 chewing_large_table2_tkrzwdb.cpp:516-541 dispatches on the number of whole keys.
#[test]
fn has_overlong_extension_reads_keys_past_sixteen_words_under_the_query() {
    let ni = ChewingKey::from_pinyin("ni").unwrap();
    let hao = ChewingKey::from_pinyin("hao").unwrap();
    let mut odd = encode_complete_key(&[ni; 17]);
    odd.push(7);
    let mut short_odd = encode_complete_key(&[ni; 8]);
    short_odd.push(7);
    for (query, row, overlong) in [
        (&[ni][..], encode_complete_key(&[ni; 16]), false),
        (&[ni], encode_complete_key(&[ni; 17]), true),
        (&[ni], odd, true),
        (&[ni], short_odd, false),
        (&[ni], encode_complete_key(&[hao; 17]), false),
        (&[], encode_complete_key(&[ni; 17]), false),
    ] {
        let dbm = DefaultStore::create_in_memory().unwrap();
        dbm.set_raw(&encode_complete_key(&[ni]), &[]).unwrap();
        dbm.set_raw(&row, &[]).unwrap();
        assert_eq!(
            ChewingTable::new(DefaultDbm::new(dbm))
                .has_overlong_extension(query)
                .unwrap(),
            overlong
        );
    }
}

// Rust walk_suggestions combines the prefix existence check and the overlong-key scan.
#[test]
fn suggestion_walk_matches_the_separate_probes() {
    let ni = ChewingKey::from_pinyin("ni").unwrap();
    let hao = ChewingKey::from_pinyin("hao").unwrap();
    let ni_hao = || {
        (
            encode_complete_key(&[ni, hao]),
            encode_items(&[PinyinIndexItem {
                token: 0x0100_0099,
                keys: vec![ni.with_tone(3), hao.with_tone(3)],
            }]),
        )
    };
    let overlong = || {
        let mut odd = encode_complete_key(&[ni; 17]);
        odd.push(7);
        (odd, Vec::new())
    };
    let marker = || (encode_complete_key(&[ni]), Vec::new());
    let cases: [Vec<(Vec<u8>, Vec<u8>)>; 5] = [
        vec![marker()],
        vec![marker(), ni_hao()],
        vec![ni_hao()],
        vec![marker(), overlong()],
        vec![marker(), ni_hao(), overlong()],
    ];
    for (case, rows) in cases.into_iter().enumerate() {
        let dbm = DefaultStore::create_in_memory().unwrap();
        for (key, value) in rows {
            dbm.set_raw(&key, &value).unwrap();
        }
        let table = ChewingTable::new(DefaultDbm::new(dbm));
        let mut fused = Vec::new();
        let fused_overlong = table
            .walk_suggestions(&[ni], |len, items| {
                let items: Vec<PinyinIndexItem> = items
                    .map(|item| PinyinIndexItem {
                        token: item.token,
                        keys: item.keys().collect(),
                    })
                    .collect();
                fused.push((len, items));
                Ok(false)
            })
            .unwrap();
        let exists = table.key_exists(&[ni]);
        let separate_overlong = exists && table.has_overlong_extension(&[ni]).unwrap();
        assert_eq!(fused_overlong, separate_overlong, "case {case}");
        if !separate_overlong {
            let expected = if case == 1 {
                vec![(
                    2,
                    vec![PinyinIndexItem {
                        token: 0x0100_0099,
                        keys: vec![ni.with_tone(3), hao.with_tone(3)],
                    }],
                )]
            } else {
                Vec::new()
            };
            assert_eq!(fused, expected, "case {case}");
        }
    }
}

// Rust RawChewingDbm::walk translates visitor stop and preserves visitor errors.
#[test]
fn raw_walk_stops_the_store_scan_and_keeps_errors_distinct() {
    use crate::dictionary::store::{DefaultStore, RawReadStore as _, WriteStore as _};
    let dir = tempfile::tempdir().expect("scratch directory");
    let path = dir.path().join(format!(
        "walk_stop.{}",
        crate::__internal::DEFAULT_STORE_EXT
    ));
    let store = DefaultStore::create(&path).unwrap();
    for i in 0_u8..8 {
        store.set_raw(&[i], &[i]).unwrap();
    }
    drop(store);
    let dbm = RawChewingDbm::new(DefaultStore::open_read_only(&path).unwrap());

    let mut seen = Vec::new();
    dbm.walk(&[2], Some(&[8]), |key, _| {
        seen.push(key[0]);
        Ok(seen.len() == 2)
    })
    .unwrap();
    assert_eq!(seen, vec![2, 3]);

    let mut count = 0;
    dbm.walk(&[2], Some(&[8]), |_, _| {
        count += 1;
        Ok(false)
    })
    .unwrap();
    assert_eq!(count, 6);

    let err = dbm
        .walk(&[2], Some(&[8]), |_, _| Err(DictError::Parse))
        .unwrap_err();
    assert!(matches!(err, DictError::Parse), "{err:?}");
}

fn native_table() -> ChewingTable {
    ChewingTable::new(
        DefaultDbm::attach(
            &crate::dictionary::user::native_fixture::system_dir().join("pinyin_index.bin"),
            crate::dictionary::store::DbmKind::Tree,
        )
        .unwrap(),
    )
}

// 074a2219 chewing_large_table2_tkrzwdb.cpp:146-149 treats a failed get as a miss.
#[test]
fn a_failed_pinyin_table_read_is_a_miss() {
    let table = native_table();
    let keys = [
        ChewingKey::from_pinyin("ni").unwrap(),
        ChewingKey::from_pinyin("hao").unwrap(),
    ];
    assert!(!table.search(&keys).unwrap().is_empty());
    crate::dictionary::store::fail_point_read_of(&index_key(&keys), 0);
    assert!(table.search(&keys).unwrap().is_empty());
}

// 074a2219 chewing_large_table2_tkrzwdb.cpp:511 skips the walk after a failed existence probe.
#[test]
fn a_failed_pinyin_table_existence_read_is_a_miss() {
    let table = native_table();
    let keys = [ChewingKey::from_pinyin("ni").unwrap()];
    assert!(table.key_exists(&keys));
    crate::dictionary::store::fail_point_read_of(&index_key(&keys), 0);
    assert!(!table.key_exists(&keys));
    assert!(
        !table
            .walk_suggestions(&keys, |_, _| panic!("a miss must not walk"))
            .unwrap()
    );
}

#[cfg(feature = "kyotocabinet")]
// 074a2219 chewing_large_table2_kyotodb.cpp:159-176 checks the body read after the size check.
#[test]
fn a_pinyin_table_body_read_failure_after_the_check_aborts() {
    const NAME: &str = "dictionary::data::chewing_table::tests::a_pinyin_table_body_read_failure_after_the_check_aborts";
    if std::env::var("OXPINYIN_DATA_CHILD").as_deref() == Ok(NAME) {
        let table = native_table();
        let key = ChewingKey::from_pinyin("ni").unwrap();
        crate::dictionary::store::fail_point_read_of(&key.to_packed().to_le_bytes(), 1);
        let _ = table.search(&[key]);
        panic!("the checked body read must abort");
    }
    let output =
        crate::dictionary::user::test_child::run_exact(NAME, [("OXPINYIN_DATA_CHILD", NAME)]);
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        assert_eq!(output.status.signal(), Some(6));
    }
    #[cfg(windows)]
    assert_eq!(
        output.status.code(),
        Some(i32::from_ne_bytes(0xC000_0409_u32.to_ne_bytes()))
    );
}
