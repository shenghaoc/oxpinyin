use super::*;

fn key(initial: u8) -> PhoneticKey {
    PhoneticKey::new(initial, 1, 1, 0)
}

fn pair(a: u8, b: u8) -> Vec<PhoneticKey> {
    vec![key(a), key(b)]
}

fn item(token: u32, keys: &[PhoneticKey]) -> Vec<u8> {
    encode_item(token, keys)
}

fn record(items: &[(u32, &[PhoneticKey])]) -> Vec<u8> {
    items
        .iter()
        .flat_map(|(token, keys)| item(*token, keys))
        .collect()
}

/// Basis: `chewing_large_table2.cpp` `ChewingTableEntry::add_index`, `remove_index`, `mask_out` at 074a2219.
#[test]
fn entry_ops_keep_the_pins_order_and_report_presence() {
    let (a, b) = (pair(2, 2), pair(3, 3));
    let mut bytes = Vec::new();
    let mut entry = Entry::new(&mut bytes, 2);
    assert!(entry.add_index(&b, 9));
    assert!(entry.add_index(&a, 7));
    assert!(entry.add_index(&a, 5));
    assert!(!entry.add_index(&a, 5));
    assert_eq!(*entry.bytes, record(&[(5, &a), (7, &a), (9, &b)]));
    assert!(!entry.remove_index(&a, 9));
    assert!(entry.remove_index(&a, 7));
    entry.mask_out(0xffff_ffff, 5);
    assert_eq!(*entry.bytes, record(&[(9, &b)]));
}

fn index(rows: &[(Vec<u8>, Vec<u8>)]) -> UserIndex {
    let mut index = UserIndex::new();
    for (key, value) in rows {
        index.push_record(key, value).unwrap();
    }
    index
}

/// Basis: `chewing_large_table2.cpp:200-219` (`add_index` writes both projections).
#[test]
fn a_loaded_record_answers_membership_without_a_side_set() {
    let keys = pair(2, 2);
    let complete = encode_complete_key(&keys);
    let incomplete = encode_incomplete_key(&keys);
    let mut index = index(&[
        (incomplete, record(&[(7, &keys)])),
        (complete, record(&[(7, &keys)])),
    ]);
    let packed: Vec<u16> = keys.iter().map(|key| key.to_packed()).collect();
    assert!(index.contains_reading(7, &packed));
    assert!(!index.contains_reading(8, &packed));
    assert!(index.add(&pair(3, 3), 9));
    assert!(index.contains_reading(
        9,
        &pair(3, 3).iter().map(|k| k.to_packed()).collect::<Vec<_>>()
    ));
}

/// Basis: `chewing_large_table2_kyotodb.cpp:311-327` (prefix markers), `chewing_large_table2.cpp:200-219`.
#[test]
fn add_and_remove_keep_prefix_markers_and_record_bytes() {
    let keys = pair(2, 3);
    let mut index = UserIndex::new();
    assert!(index.add(&keys, 7));
    let complete = encode_complete_key(&keys);
    let incomplete = encode_incomplete_key(&keys);
    assert_eq!(
        index.record(&complete).as_deref(),
        Some(record(&[(7, &keys)]).as_slice())
    );
    assert_eq!(
        index.record(&incomplete).as_deref(),
        Some(record(&[(7, &keys)]).as_slice())
    );
    assert_eq!(index.record(&complete[..2]).as_deref(), Some(&[][..]));
    assert!(!index.add(&keys, 7));
    assert!(index.remove(&keys, 7));
    assert!(
        index
            .record(&complete)
            .as_deref()
            .is_some_and(|bytes| bytes.is_empty())
    );
    assert!(!index.remove(&keys, 7));
}

/// Basis: `chewing_large_table2_tkrzwdb.cpp:511-512` (`Get(prefix)` gate; an empty marker is a row).
#[test]
fn has_prefix_probes_existing_and_new_markers() {
    let full = pair(1, 2);
    let mut index = index(&[(encode_complete_key(&full), record(&[(7, &full)]))]);
    assert!(!index.has_prefix(&full[..1]));
    assert!(index.suggest(&full[..1]).is_empty());
    assert!(index.has_prefix(&full));
    assert!(!index.has_prefix(&pair(3, 4)[..1]));
    assert!(index.add(&pair(3, 4), 8));
    assert!(
        index
            .record(&encode_complete_key(&pair(3, 4)[..1]))
            .is_some_and(|bytes| bytes.is_empty())
    );
    assert!(index.has_prefix(&pair(3, 4)[..1]));
    assert!(!index.has_prefix(&pair(5, 6)[..1]));
}

fn toned(initial: u8, tone: u8) -> PhoneticKey {
    PhoneticKey::new(initial, 1, 1, tone)
}

/// Basis: Rust contract (the stack key equals the encoders' bytes up to `MAX_PHRASE_LENGTH`).
#[test]
fn query_key_builds_the_encoders_bytes_on_the_stack() {
    let complete = [toned(2, 3), toned(4, 0)];
    assert_eq!(*query_key(&complete), *encode_complete_key(&complete));
    let incomplete = [toned(2, 3), PhoneticKey::new(4, 0, 0, 0)];
    assert_eq!(*query_key(&incomplete), *encode_incomplete_key(&incomplete));
    let longest = [toned(5, 1); MAX_PHRASE_LENGTH];
    assert_eq!(*query_key(&longest), *encode_complete_key(&longest));
}

/// Basis: `chewing_large_table2.cpp:161-172` (record order, duplicates kept), `pinyin_phrase3.h:111-142`.
#[test]
fn search_filters_a_mixed_tone_row_in_stored_order() {
    let (one, two, none) = (
        [toned(2, 1), toned(3, 4)],
        [toned(2, 2), toned(3, 4)],
        [toned(2, 0), toned(3, 0)],
    );
    let row = record(&[(9, &two), (7, &one), (8, &none), (7, &one), (6, &two)]);
    let index = index(&[(encode_complete_key(&one), row)]);
    assert_eq!(index.search(&one), [7, 8, 7]);
    assert_eq!(index.search(&two), [9, 8, 6]);
    assert_eq!(index.search(&[toned(2, 3), toned(3, 4)]), [8]);
    assert_eq!(index.search(&[toned(2, 1), toned(3, 5)]), [8]);
}

/// Basis: divergence register, policy row 129 (a partial record answers its whole records).
#[test]
fn a_misaligned_row_answers_its_whole_records() {
    let keys = pair(2, 3);
    let mut row = record(&[(7, &keys), (8, &keys)]);
    row.push(0);
    let longer = [key(2), key(3), key(4)];
    let mut longer_row = record(&[(9, &longer)]);
    longer_row.pop();
    let mut index = index(&[
        (encode_complete_key(&keys), row),
        (encode_complete_key(&longer), longer_row),
    ]);
    assert!(index.has_record(&keys));
    assert_eq!(index.search(&keys), [7, 8]);
    assert!(index.suggest(&keys).is_empty());

    let suggestion = [key(2), key(3), key(5)];
    let mut suggestion_row = record(&[(10, &suggestion)]);
    suggestion_row.push(0);
    index
        .push_record(&encode_complete_key(&suggestion), &suggestion_row)
        .unwrap();
    assert_eq!(index.suggest(&keys), [10]);
    assert!(index.contains_reading(10, &suggestion.map(PhoneticKey::to_packed)));
}

/// Basis: `chewing_large_table2.cpp` `search_suggestion` at 074a2219, `pinyin_phrase3.h:111-142`.
#[test]
fn suggest_filters_longer_records_with_tones() {
    let prefix = [toned(2, 1)];
    let (one, two) = ([toned(2, 1), toned(3, 2)], [toned(2, 2), toned(3, 2)]);
    let index = index(&[
        (encode_complete_key(&prefix), Vec::new()),
        (
            encode_complete_key(&one),
            record(&[(5, &two), (4, &one), (4, &one)]),
        ),
    ]);
    assert_eq!(index.suggest(&prefix), [4, 4]);
    assert_eq!(index.suggest(&[toned(2, 0)]), [5, 4, 4]);
}

/// `pinyin_compare_with_tones` (`074a2219 pinyin_phrase3.h:111-142`) over decoded keys.
fn pin_compare_with_tones(lhs: &[PhoneticKey], rhs: &[PhoneticKey]) -> i32 {
    for (lhs, rhs) in lhs.iter().zip(rhs) {
        let result = i32::from(lhs.initial) - i32::from(rhs.initial);
        if result != 0 {
            return result;
        }
    }
    for (lhs, rhs) in lhs.iter().zip(rhs) {
        if (lhs.middle == rhs.middle && lhs.final_ == rhs.final_)
            || (lhs.middle == 0 && lhs.final_ == 0)
            || (rhs.middle == 0 && rhs.final_ == 0)
        {
            continue;
        }
        let middle = i32::from(lhs.middle) - i32::from(rhs.middle);
        if middle != 0 {
            return middle;
        }
        return i32::from(lhs.final_) - i32::from(rhs.final_);
    }
    for (lhs, rhs) in lhs.iter().zip(rhs) {
        if lhs.tone == rhs.tone || lhs.tone == 0 || rhs.tone == 0 {
            continue;
        }
        return i32::from(lhs.tone) - i32::from(rhs.tone);
    }
    0
}

/// Basis: `pinyin_phrase3.h:111-142`; the in-place compare equals the decoding compare.
#[test]
fn the_in_place_compare_agrees_with_decoding_for_every_packed_word() {
    let mut queries = Vec::new();
    for initial in [0, 1, 23, 31, 32, 40] {
        for (middle, final_) in [(0, 0), (0, 3), (1, 0), (2, 17), (3, 31), (4, 0), (0, 32)] {
            for tone in [0, 1, 5, 7, 8] {
                queries.push(PhoneticKey::new(initial, middle, final_, tone));
            }
        }
    }
    let mut record = [0u8; 6];
    for word in 0..=u16::MAX {
        record[4..].copy_from_slice(&word.to_le_bytes());
        let stored = [PhoneticKey::from_packed(word)];
        for query in &queries {
            assert_eq!(
                record_matches_with_tones(std::slice::from_ref(query), &record),
                pin_compare_with_tones(std::slice::from_ref(query), &stored) == 0,
                "word {word:#06x} query {query:?}",
            );
        }
    }
}

/// Basis: `chewing_large_table2_tkrzwdb.cpp:419-491` (the mask walk removes the named token).
#[test]
fn mask_keeps_berkeley_db_records_independent() {
    let (a, b) = (pair(1, 1), pair(2, 2));
    let mut index = index(&[
        (encode_complete_key(&a), record(&[(1, &a), (5, &a)])),
        (encode_complete_key(&b), record(&[(2, &b)])),
    ]);
    index.mask(0xffff_ffff, 5);
    assert_eq!(
        index.record(&encode_complete_key(&a)).as_deref(),
        Some(record(&[(1, &a)]).as_slice())
    );
    assert_eq!(
        index.record(&encode_complete_key(&b)).as_deref(),
        Some(record(&[(2, &b)]).as_slice())
    );
}

/// Two length-2 keys in walk order: `short` with one item, then `long` with two.
#[cfg(not(feature = "bdb"))]
fn short_then_long() -> (Vec<PhoneticKey>, Vec<PhoneticKey>) {
    let (x, y) = (pair(1, 1), pair(2, 2));
    if encode_complete_key(&x) < encode_complete_key(&y) {
        (x, y)
    } else {
        (y, x)
    }
}

#[cfg(not(feature = "bdb"))]
fn long_record(long: &[PhoneticKey]) -> Vec<u8> {
    record(&[(2, long), (3, long)])
}

/// The short record after a mask that removes nothing, with `tail` appended.
#[cfg(not(feature = "bdb"))]
fn masked_short(short: &[PhoneticKey], tail: &[u8]) -> Vec<u8> {
    let mut expected = record(&[(1, short)]);
    expected.extend_from_slice(tail);
    expected
}

/// Basis: `074a2219 chewing_large_table2_bdb.cpp:498-506` (each record is its own chunk).
#[cfg(feature = "bdb")]
#[test]
fn a_mask_pass_starts_every_record_from_its_own_bytes() {
    let (x, y) = (pair(1, 1), pair(2, 2));
    let (short, long) = if encode_complete_key(&x) < encode_complete_key(&y) {
        (x, y)
    } else {
        (y, x)
    };
    let long_items = record(&[(2, &long), (3, &long)]);
    let mut index = index(&[
        (encode_complete_key(&short), record(&[(1, &short)])),
        (encode_complete_key(&long), long_items.clone()),
    ]);
    for _ in 0..2 {
        index.mask(0xffff_ffff, 99);
        assert_eq!(
            index.record(&encode_complete_key(&short)).as_deref(),
            Some(record(&[(1, &short)]).as_slice())
        );
        assert_eq!(
            index.record(&encode_complete_key(&long)).as_deref(),
            Some(long_items.as_slice())
        );
    }
}

/// Basis: `074a2219 chewing_large_table2_kyotodb.cpp:160-174,471-478`, `memory_chunk.h:290-296`.
#[cfg(not(feature = "bdb"))]
#[test]
fn a_search_hit_leaves_its_record_in_the_entry_the_next_mask_starts_from() {
    let (short, long) = short_then_long();
    let rows = [
        (encode_complete_key(&short), record(&[(1, &short)])),
        (encode_complete_key(&long), long_record(&long)),
    ];

    let mut searched = index(&rows);
    searched.note_search(&long);
    searched.mask(0xffff_ffff, 99);
    let item_len = record(&[(2, &long)]).len();
    assert_eq!(
        searched.record(&encode_complete_key(&short)).as_deref(),
        Some(masked_short(&short, &long_record(&long)[item_len..]).as_slice())
    );
    assert_eq!(
        searched.record(&encode_complete_key(&long)).as_deref(),
        Some(long_record(&long).as_slice())
    );
}

/// Basis: `074a2219 chewing_large_table2_kyotodb.cpp:459-479` (entries outlive the walk), `memory_chunk.h:290-296`.
#[cfg(not(feature = "bdb"))]
#[test]
fn a_second_mask_starts_from_the_chunks_the_first_left_in_the_entries() {
    let (short, long) = short_then_long();
    let mut index = index(&[
        (encode_complete_key(&short), record(&[(1, &short)])),
        (encode_complete_key(&long), long_record(&long)),
    ]);
    index.mask(0xffff_ffff, 99);
    assert_eq!(
        index.record(&encode_complete_key(&short)).as_deref(),
        Some(record(&[(1, &short)]).as_slice())
    );
    index.mask(0xffff_ffff, 99);
    let item_len = record(&[(2, &long)]).len();
    assert_eq!(
        index.record(&encode_complete_key(&short)).as_deref(),
        Some(masked_short(&short, &long_record(&long)[item_len..]).as_slice())
    );
    assert_eq!(
        index.record(&encode_complete_key(&long)).as_deref(),
        Some(long_record(&long).as_slice())
    );
}

/// Basis: `074a2219 chewing_large_table2_kyotodb.cpp:34-50,229-233,541-582` (each visit ends with `set_size(0)`).
#[cfg(not(feature = "bdb"))]
#[test]
fn a_suggestion_empties_the_entries_of_the_lengths_it_visits() {
    let (short, long) = short_then_long();
    let prefix = &long[..1];
    let mut index = index(&[
        (encode_complete_key(prefix), Vec::new()),
        (encode_complete_key(&short), record(&[(1, &short)])),
        (encode_complete_key(&long), long_record(&long)),
    ]);
    index.note_search(&long);
    index.note_suggestion(prefix);
    index.mask(0xffff_ffff, 99);
    assert_eq!(
        index.record(&encode_complete_key(&short)).as_deref(),
        Some(record(&[(1, &short)]).as_slice())
    );
    assert_eq!(
        index.record(&encode_complete_key(prefix)).as_deref(),
        Some(&[][..])
    );
}

/// Basis: `074a2219 chewing_large_table2_kyotodb.cpp:541-544`, `_tkrzwdb.cpp:511-512` (absent prefix returns first).
#[cfg(not(feature = "bdb"))]
#[test]
fn a_suggestion_on_an_absent_prefix_key_leaves_the_entries_alone() {
    let (short, long) = short_then_long();
    let mut index = index(&[
        (encode_complete_key(&short), record(&[(1, &short)])),
        (encode_complete_key(&long), long_record(&long)),
    ]);
    index.note_search(&long);
    index.note_suggestion(&long[..1]);
    index.mask(0xffff_ffff, 99);
    let item_len = record(&[(2, &long)]).len();
    assert_eq!(
        index.record(&encode_complete_key(&short)).as_deref(),
        Some(masked_short(&short, &long_record(&long)[item_len..]).as_slice()),
    );
}

#[test]
fn dense_mask_keeps_record_padding_and_partial_tail() {
    // One key per record: four token bytes, two key bytes, two padding bytes.
    let record = |token: u8| [token, 0, 0, 0, token, 1, 0xff, token];
    let mut bytes: Vec<_> = (0..8).flat_map(record).collect();
    bytes.extend([0xaa, 0xbb]);
    Entry::new(&mut bytes, 1).mask_out(1, 0);
    let mut expected = [record(1), record(3), record(5), record(7)].concat();
    expected.extend([0xaa, 0xbb]);
    assert_eq!(bytes, expected);
}
