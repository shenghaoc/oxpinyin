use super::{
    SentencePhrase, for_each_stored_word_bytes, phrase_text_bytes, phrase_text_len,
    stored_words_text_len,
};
use crate::dictionary::vocab::PhraseText;

// Rust encoding borrows scalar bytes and owns stored encoding, cutting at the first zero as lookup.cpp:39–68 does.
#[test]
fn scalar_text_is_borrowed_and_nul_text_is_encoded() {
    for (text, borrowed, expected) in [
        (PhraseText::from("甲乙"), true, "甲乙"),
        (PhraseText::from("甲\0乙"), false, "甲"),
    ] {
        let bytes = phrase_text_bytes(&text);
        assert_eq!(matches!(bytes, std::borrow::Cow::Borrowed(_)), borrowed);
        assert_eq!(bytes.as_ref(), expected.as_bytes());
    }
}

// Rust phrase_text_bytes preserves the historical UCS-4 encoding widths used at the pin's GLib boundary.
#[test]
fn stored_non_scalars_take_glibs_historical_encoding() {
    for (text, expected) in [
        (
            PhraseText::from_words([0x7532, 0xD800, 0x4E59]).unwrap(),
            &[0xE7, 0x94, 0xB2, 0xED, 0xA0, 0x80, 0xE4, 0xB9, 0x99][..],
        ),
        (
            PhraseText::from_words([0x11_0000]).unwrap(),
            &[0xF4, 0x90, 0x80, 0x80][..],
        ),
        (
            PhraseText::from_stored_parts(vec![0x20_0000], 1),
            &[0xF8, 0x88, 0x80, 0x80, 0x80][..],
        ),
        (
            PhraseText::from_stored_parts(vec![0x400_0000], 1),
            &[0xFC, 0x84, 0x80, 0x80, 0x80, 0x80][..],
        ),
        (
            PhraseText::from_stored_parts(vec![0xFFFF_FFFF], 1),
            &[0xFF, 0xBF, 0xBF, 0xBF, 0xBF, 0xBF][..],
        ),
    ] {
        assert_eq!(phrase_text_bytes(&text).as_ref(), expected);
    }
}

// Rust phrase_text_len promises the byte length of phrase_text_bytes without performing the encoding.
#[test]
fn length_matches_the_encoding_without_encoding() {
    for text in [
        PhraseText::from("甲乙"),
        PhraseText::from("甲\0乙"),
        PhraseText::from(""),
        PhraseText::from_words([0x41, 0x7FF, 0x7532, 0xD800, 0x1_F600]).unwrap(),
        PhraseText::from_words([0x20_0000, 0x400_0000, 0x7FFF_FFFF]).unwrap(),
    ] {
        assert_eq!(
            phrase_text_len(&text),
            phrase_text_bytes(&text).len(),
            "{text:?}"
        );
    }
}

// Rust's direct writer is phrase_text_bytes of from_stored_words's text: g_ucs4_to_utf8 at
// pinyin.cpp:715-716, NULL for an unreadable word or a word at or above 0x80000000 before the
// first zero (lookup.cpp:39-68).
#[test]
fn stored_words_are_written_as_their_text_encodes() {
    for words in [
        vec![],
        vec![Some(0x7532), Some(0x4E59)],
        vec![Some(0x41), Some(0x7FF), Some(0xD800), Some(0x1_F600)],
        vec![
            Some(0x11_0000),
            Some(0x20_0000),
            Some(0x400_0000),
            Some(0x7FFF_FFFF),
        ],
        vec![Some(0x7532), Some(0), Some(0x4E59)],
        vec![Some(0), Some(0x8000_0000)],
        vec![Some(0x7532), Some(0x8000_0000)],
        vec![Some(0x7532), None],
        vec![Some(0x7532), Some(0), None],
        vec![Some(0x41), Some(0x8000_0000), Some(0x42)],
    ] {
        let expected = PhraseText::from_stored_words(words.iter().copied())
            .map(|text| phrase_text_bytes(&text).into_owned());
        let len = stored_words_text_len(words.iter().copied());
        assert_eq!(len, expected.as_ref().map(Vec::len), "{words:?}");
        if len.is_some() {
            let mut bytes = Vec::new();
            for_each_stored_word_bytes(words.iter().copied(), |word| {
                assert!(!word.is_empty() && !word.contains(&0), "{words:?}");
                bytes.extend_from_slice(word);
            });
            assert_eq!(Some(bytes), expected, "{words:?}");
        }
    }
    // A refused word ends the emission before it.
    let refused = [Some(0x41), Some(0x8000_0000), Some(0x42)];
    assert_eq!(stored_words_text_len(refused), None);
    let mut bytes = Vec::new();
    for_each_stored_word_bytes(refused, |word| bytes.extend_from_slice(word));
    assert_eq!(bytes, b"A");
}

// A sentence phrase's bytes are the converted text, NULL where g_ucs4_to_utf8 refuses
// (lookup.cpp:39-68); its str is those bytes when they are UTF-8.
#[test]
fn a_sentence_phrase_reads_as_bytes_and_as_utf8_text() {
    let words = |words: &[u32]| SentencePhrase::from_words(words.iter().copied().collect());
    let text = SentencePhrase::from_text(PhraseText::from("甲乙"));
    assert!(matches!(
        text.text_bytes(),
        Some(std::borrow::Cow::Borrowed(_))
    ));
    assert_eq!(text.text_str().as_deref(), Some("甲乙"));
    for (phrase, bytes, str) in [
        (
            words(&[0x7532, 0x4E59]),
            Some("甲乙".as_bytes()),
            Some("甲乙"),
        ),
        (
            words(&[0x7532, 0, 0x4E59]),
            Some("甲".as_bytes()),
            Some("甲"),
        ),
        (
            words(&[0x7532, 0xD800]),
            Some(&[0xE7, 0x94, 0xB2, 0xED, 0xA0, 0x80][..]),
            None,
        ),
        (words(&[0x7532, 0x8000_0000]), None, None),
    ] {
        assert_eq!(phrase.text_bytes().as_deref(), bytes);
        assert_eq!(phrase.text_len(), bytes.map(<[u8]>::len));
        assert_eq!(phrase.text_str().as_deref(), str);
    }
}
