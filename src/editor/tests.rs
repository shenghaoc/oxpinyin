use super::*;

// 074a2219 zhuyin.cpp:348 sets the default tone options.
#[test]
fn default_zhuyin_options_use_and_force_tone_without_incomplete() {
    assert!(ZHUYIN_DEFAULT_OPTION_WORD.contains(crate::editor::OptionBits::USE_TONE));
    assert!(ZHUYIN_DEFAULT_OPTION_WORD.contains(crate::editor::OptionBits::FORCE_TONE));
    assert!(!ZHUYIN_DEFAULT_OPTION_WORD.contains(crate::editor::OptionBits::PINYIN_INCOMPLETE));
}
