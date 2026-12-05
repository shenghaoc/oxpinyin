//! The sort options of a libpinyin candidate guess.

// The flag values come from sort_option_t in pinyin.h:56-65 at 074a2219.

bitflags::bitflags! {
    /// How [`Session::guess_candidates`](crate::editor::Session::guess_candidates) of a
    /// libpinyin session orders and fills the candidate list.
    ///
    /// The default set is empty. [`Self::from_bits_retain`] keeps unnamed bits from a C
    /// sort word; the guess ignores them, as the pin does.
    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
    pub struct SortOptions: u32 {
        /// Leaves out the rows of the sentence guess, which otherwise head the list
        /// (`SORT_WITHOUT_SENTENCE_CANDIDATE`; `pinyin.cpp:2295-2296`).
        const WITHOUT_SENTENCE_CANDIDATE = 0x1;
        /// Leaves out the row of a phrase longer than the input
        /// (`SORT_WITHOUT_LONGER_CANDIDATE`; `pinyin.cpp:2292-2293`).
        const WITHOUT_LONGER_CANDIDATE = 0x2;
        /// Ranks longer phrases first (`SORT_BY_PHRASE_LENGTH`).
        const BY_PHRASE_LENGTH = 0x4;
        /// Ranks phrases over more pinyin first (`SORT_BY_PINYIN_LENGTH`).
        const BY_PINYIN_LENGTH = 0x8;
        /// Ranks more frequent phrases first (`SORT_BY_FREQUENCY`).
        const BY_FREQUENCY = 0x10;
    }
}
