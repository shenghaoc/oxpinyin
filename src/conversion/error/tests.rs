use super::abort_toned_incomplete;

fn key(text: &str) -> crate::input::syllable_key::SyllableKey {
    crate::input::syllable_key::SyllableKey::from_text(text).expect("key")
}

// Basis: pinyin_phrase3.h:148–154 at 074a2219.
#[test]
fn only_a_toned_first_initial_only_key_is_the_table_assert() {
    abort_toned_incomplete(&[key("h"), key("n")], &[0, 4]);
    abort_toned_incomplete(&[key("ni")], &[4]);
}

// Basis: pinyin_phrase3.h:148–154 at 074a2219.
#[test]
#[should_panic(expected = "the pin asserts at pinyin_phrase3.h:152")]
fn a_toned_initial_only_key_behind_a_complete_key_aborts() {
    abort_toned_incomplete(&[key("ni"), key("n")], &[3, 4]);
}
