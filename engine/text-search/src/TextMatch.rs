/// Ordered lexical quality: exact, prefix, word-prefix/cross-field, then fuzzy.
/// Usage and destination preferences belong to the caller, not the matcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextMatch {
    pub tier: u8,
    pub score: u32
}

impl TextMatch {
    pub const EXACT: Self = Self {
        tier: 3,
        score: u32::MAX
    };
    pub const PREFIX: Self = Self {
        tier: 2,
        score: u32::MAX - 1
    };
    pub const WORD_OR_INFIX: Self = Self {
        tier: 1,
        score: u32::MAX - 2
    };
    pub const CROSS_FIELD: Self = Self {
        tier: 1,
        score: u32::MAX - 3
    };
}
