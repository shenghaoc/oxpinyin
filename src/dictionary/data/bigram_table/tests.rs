use super::*;

use std::sync::Mutex;

struct ScriptedDbm {
    answers: Mutex<Vec<Option<Vec<u8>>>>,
    reads: Mutex<Vec<Vec<u8>>>,
}

impl ScriptedDbm {
    fn new(mut answers: Vec<Option<Vec<u8>>>) -> Self {
        answers.reverse();
        Self {
            answers: Mutex::new(answers),
            reads: Mutex::new(Vec::new()),
        }
    }
}

impl crate::dictionary::store::RawReadStore for &ScriptedDbm {
    fn open_read_only(_path: &Path) -> Result<Self, crate::dictionary::store::StoreError> {
        unreachable!("the scripted store is borrowed")
    }

    fn get_raw(
        &self,
        key: &[u8],
        value: &mut Vec<u8>,
    ) -> Result<bool, crate::dictionary::store::StoreError> {
        self.reads.lock().unwrap().push(key.to_vec());
        value.clear();
        let stored = self.answers.lock().unwrap().pop().expect("a scripted read");
        if let Some(bytes) = stored {
            value.extend(bytes);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn open_hash_read_only(_path: &Path) -> Result<Self, crate::dictionary::store::StoreError> {
        unreachable!("the double never opens a hash")
    }

    fn native_keys(
        &self,
        _keys: &mut Vec<Vec<u8>>,
    ) -> Result<(), crate::dictionary::store::StoreError> {
        unreachable!("the bigram reader never enumerates keys")
    }

    fn contains_raw(&self, _key: &[u8]) -> Result<bool, crate::dictionary::store::StoreError> {
        unreachable!("the bigram reader never checks")
    }

    fn scan_raw(
        &self,
        _lo: std::ops::Bound<&[u8]>,
        _hi: std::ops::Bound<&[u8]>,
        _visit: impl FnMut(
            &[u8],
            &[u8],
        ) -> Result<
            crate::dictionary::store::Flow,
            crate::dictionary::store::StoreError,
        >,
    ) -> Result<(), crate::dictionary::store::StoreError> {
        unreachable!("the bigram reader never walks")
    }
}

fn stored(total: u32, records: &[(u32, u32)]) -> Vec<u8> {
    encode_single_gram(total, records)
}

// 074a2219 ngram_tkrzwdb.cpp:102-121 reads the attached DBM on each load, and
// ngram_kyotodb.cpp:131-139 into a chunk it reuses: a recycled row buffer is the next read's.
#[test]
fn every_predecessor_is_read_on_each_load() {
    let token = 1;
    let first = stored(3, &[(0x0100_0002, 3)]);
    let second = stored(5, &[(0x0100_0002, 5)]);
    let dbm = ScriptedDbm::new(vec![Some(first.clone()), Some(second.clone()), None]);
    let table = BigramTable::new(RawChewingDbm::new(&dbm));
    let one = table.load_raw_successors(token).unwrap().unwrap();
    assert_eq!(one, first);
    let address = one.as_ptr();
    table.recycle(one);
    let two = table.load_raw_successors(token).unwrap().unwrap();
    assert_eq!(two, second);
    assert_eq!(two.as_ptr(), address, "the read reuses the recycled buffer");
    assert!(table.load_raw_successors(token).unwrap().is_none());
    assert_eq!(*dbm.reads.lock().unwrap(), vec![encode_token_key(token); 3]);
}

struct FailingStore {
    after_check: bool,
}

impl crate::dictionary::store::RawReadStore for FailingStore {
    fn open_read_only(_path: &Path) -> Result<Self, crate::dictionary::store::StoreError> {
        unreachable!("the double is built in memory")
    }

    fn get_raw(
        &self,
        _key: &[u8],
        value: &mut Vec<u8>,
    ) -> Result<bool, crate::dictionary::store::StoreError> {
        value.extend_from_slice(b"stale");
        Err(if self.after_check {
            crate::dictionary::store::StoreError::ReadAfterCheck
        } else {
            crate::dictionary::store::StoreError::Backend("injected".into())
        })
    }

    fn open_hash_read_only(_path: &Path) -> Result<Self, crate::dictionary::store::StoreError> {
        unreachable!("the double never opens a hash")
    }

    fn native_keys(
        &self,
        _keys: &mut Vec<Vec<u8>>,
    ) -> Result<(), crate::dictionary::store::StoreError> {
        unreachable!("the bigram reader never enumerates keys")
    }

    fn contains_raw(&self, _key: &[u8]) -> Result<bool, crate::dictionary::store::StoreError> {
        unreachable!("the bigram reader never checks")
    }

    fn scan_raw(
        &self,
        _lo: std::ops::Bound<&[u8]>,
        _hi: std::ops::Bound<&[u8]>,
        _visit: impl FnMut(
            &[u8],
            &[u8],
        ) -> Result<
            crate::dictionary::store::Flow,
            crate::dictionary::store::StoreError,
        >,
    ) -> Result<(), crate::dictionary::store::StoreError> {
        unreachable!("the bigram reader never scans")
    }
}

// 074a2219 ngram_tkrzwdb.cpp:111-114 and ngram_kyotodb.cpp:131-139 distinguish a miss from a checked body failure.
#[test]
fn native_read_failures_follow_the_check_result() {
    let token = 0x0100_0010;
    for after_check in [false, true] {
        let dbm = crate::dictionary::data::chewing_table::RawChewingDbm::new(FailingStore {
            after_check,
        });
        let mut value = b"left over".to_vec();
        let result = dbm.get_bigram(&encode_token_key(token), &mut value);
        if after_check {
            assert!(matches!(
                result,
                Err(DictError::Table(
                    crate::dictionary::data::TableError::Store(
                        crate::dictionary::store::StoreError::ReadAfterCheck
                    )
                ))
            ));
        } else {
            assert!(!result.unwrap());
            assert!(value.is_empty());
        }
    }
}
