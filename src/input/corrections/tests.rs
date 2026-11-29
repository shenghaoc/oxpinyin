use super::*;
use crate::input::parser::{FullPinyinScheme, ZhuyinScheme};

// Rust contract: scheme dispatch accepts the header discriminants.
#[test]
fn scheme_dispatch_covers_the_header_discriminants_and_nothing_else() {
    for value in 0..=4 {
        assert_eq!(
            FullPinyinScheme::try_from(value).is_ok(),
            (1..=3).contains(&value)
        );
    }
    for value in 0..=10 {
        assert_eq!(
            ZhuyinScheme::try_from(value).is_ok(),
            (1..=9).contains(&value)
        );
    }
    assert_eq!(ZhuyinScheme::try_from(7), Ok(ZhuyinScheme::StandardDvorak));
    for value in 0..=7 {
        assert_eq!(double_scheme(value).is_some(), (1..=6).contains(&value));
    }
}
