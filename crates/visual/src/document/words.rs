//! The words of a document read on their own, for what takes them from outside
//! of one. Each is what [`kind_word`](super::kind_word),
//! [`pin_word`](super::pin_word) and [`type_word`](super::type_word) write,
//! in the current schema only.

use super::dialect::{Dialect, SCHEMA_VERSION};
use super::{FormatError, decode, names, values};
use crate::graph::{DataType, Kind, Pin};
use crate::semantic::{Content, Structure};

/// The content that `records` state, in the words
/// [`declaration_records`](super::declaration_records) writes one with.
pub fn read_content(records: &str) -> Result<Content, FormatError> {
    decode::content(records)
}

/// The structure that `records` state, in the same words.
pub fn read_structure(records: &str) -> Result<Structure, FormatError> {
    decode::structure(records)
}

/// The kind of node `word` names. What this version does not know has none.
pub fn read_kind(word: &str) -> Option<Kind> {
    names::kind(word, Dialect(SCHEMA_VERSION))
}

/// The pin `word` names.
pub fn read_pin(word: &str) -> Option<Pin> {
    names::pin(word)
}

/// The data type `word` names.
pub fn read_type(word: &str) -> Option<DataType> {
    values::read_type(word, Dialect(SCHEMA_VERSION))
}

#[cfg(test)]
mod tests {
    use super::super::{kind_word, literal_text, pin_word, read_literal, type_word};
    use super::{read_kind, read_pin, read_type};
    use crate::semantic::Unknown;

    #[test]
    fn a_word_is_read_as_it_is_written() {
        let kept = Unknown::default();
        for word in [
            "branch",
            "literal-i64",
            "add-i64",
            "get=4",
            "set=4",
            "call=7",
            "entry=7",
            "emit=2",
            "select:string",
            "reroute-exec",
        ] {
            let written = read_kind(word).and_then(|kind| kind_word(kind, &kept));
            assert_eq!(written.as_deref(), Some(word), "{word}");
        }
        for word in ["enter", "next", "value", "p12", "#3"] {
            let written = read_pin(word).and_then(|pin| pin_word(pin, &kept));
            assert_eq!(written.as_deref(), Some(word), "{word}");
        }
        for word in ["i64", "string", "struct=3", "list:map:string:enum=1"] {
            let written = read_type(word).map(type_word);
            assert_eq!(written.as_deref(), Some(word), "{word}");
        }
        for text in ["i64 -3", "bool true", r#"string "a b""#] {
            let written = read_literal(text).map(|held| literal_text(&held));
            assert_eq!(written.as_deref(), Some(text), "{text}");
        }
        assert_eq!(read_kind("no-such-kind"), None);
        assert_eq!(read_pin("p012"), None);
        assert_eq!(read_type("f32"), None);
        assert_eq!(read_literal("i64 x"), None);
    }
}
