//! The signatures a save is checked against: made from the text that gives the content its meaning.

/// What the other sections wrote, which the signatures of the content are made of.
pub(crate) struct Parts<'a> {
    pub items: Option<&'a str>,
    pub quests: Option<&'a str>,
    pub dialogues: Option<&'a str>,
}

/// One signature: the name of what it signs and the texts that give it meaning, in order. Zero
/// is kept for content with none, so it is never made here.
const HEX: &[u8; 16] = b"0123456789abcdef";

pub(super) fn signed(what: &str, texts: &[&str]) -> String {
    let mut hash = crate::Fnv::new();
    hash.field(what.as_bytes());
    for text in texts {
        hash.blob(text.as_bytes());
    }
    literal(hash.finish() | 1)
}

/// A 64-bit value as the source writes it, in all its sixteen digits.
pub(super) fn literal(value: u64) -> String {
    let mut text = String::with_capacity(18);
    text.push_str("0x");
    for shift in (0..16).rev() {
        let nibble = usize::try_from((value >> (shift * 4)) & 0xf).map_or(0, usize::from);
        text.push(HEX.get(nibble).map_or('0', |digit| char::from(*digit)));
    }
    text
}
