use super::{CandidateKey, CandidateRewrite, Candidates};
use crate::editor::{Pinyin, PinyinCandidateKind};
use crate::input::Column;

const KEY: CandidateKey = CandidateKey {
    token: None,
    begin: Column::new(0),
    end: Column::new(0),
    nbest_index: 0,
};

fn push(list: &mut Candidates<Pinyin>, text: &[u8]) -> bool {
    list.push(text, PinyinCandidateKind::Normal, KEY)
}

/// The text of a row, after a check that the row's pointer addresses it and that a
/// NUL ends it in the buffer.
fn c_text(list: &Candidates<Pinyin>, index: usize) -> &[u8] {
    let row = &list[index];
    let terminated = list.terminated_text(row);
    assert_eq!(
        row.text_c_str().unwrap().as_ptr().cast::<u8>(),
        terminated.as_ptr()
    );
    assert_eq!(row.text_c_str().unwrap().to_bytes_with_nul(), terminated);
    let (nul, text) = terminated.split_last().expect("a terminator");
    assert_eq!(*nul, 0);
    text
}

// Rust contract: a row's text is NUL-free bytes, terminated in the buffer.
#[test]
fn texts_are_terminated_and_addressable() {
    let mut list = Candidates::<Pinyin>::new();
    assert!(push(&mut list, "你好".as_bytes()));
    assert!(push(&mut list, b""));
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].text_c_str().unwrap().to_bytes(), "你好".as_bytes());
    assert_eq!(list[0].text(), Some("你好"));
    assert_eq!(list[1].text_c_str().unwrap().to_bytes(), b"");
    assert_eq!(c_text(&list, 0), "你好".as_bytes());
    assert_eq!(c_text(&list, 1), b"");
    assert!(!push(&mut list, b"a\0b"), "an interior NUL is refused");
    assert_eq!(list.len(), 2);
    assert!(push(&mut list, &[0xff]));
    assert_eq!(list[2].text(), None, "the bytes are not UTF-8");
    assert_eq!(list[2].text_c_str().unwrap().to_bytes(), [0xff]);
    list.clear();
    assert!(list.is_empty());
}

// Rust contract: a text buffer that moves gives every row with text its new address;
// a row with no text keeps none (pinyin.cpp:110, the sole unreadable row).
#[test]
fn growth_repoints_every_row() {
    let mut list = Candidates::<Pinyin>::new();
    list.push_textless(PinyinCandidateKind::Normal, KEY);
    for _ in 0..64 {
        assert!(push(&mut list, b"abcdefgh"));
    }
    list.reserve(8, 4096);
    assert!(list[0].text_c_str().is_none());
    assert_eq!(list[0].text(), None);
    for index in 1..list.len() {
        assert_eq!(c_text(&list, index), b"abcdefgh");
    }
}

// pinyin.cpp:2468-2494: the prepended rows come first, in their order.
#[test]
fn the_last_rows_move_to_the_front_with_their_texts() {
    let mut list = Candidates::<Pinyin>::new();
    for text in [&b"x"[..], b"yy", b"1", b"2"] {
        assert!(push(&mut list, text));
    }
    list.move_last_to_front(2);
    let texts: Vec<&[u8]> = (0..list.len()).map(|index| c_text(&list, index)).collect();
    assert_eq!(texts, [&b"1"[..], b"2", b"x", b"yy"]);
}

// pinyin.cpp:2559-2562: the choose writes the type and the token of the row.
#[test]
fn a_rewrite_changes_the_kind_and_the_token() {
    let mut list = Candidates::<Pinyin>::new();
    assert!(list.push(b"a", PinyinCandidateKind::Addon, KEY));
    list[0].apply(CandidateRewrite::new(PinyinCandidateKind::Normal, 7));
    assert_eq!(list[0].kind(), PinyinCandidateKind::Normal);
    assert_eq!(list[0].key().token, Some(7));
}
