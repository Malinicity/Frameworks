//! What the editor takes as the name of one file or folder, exactly as written.

/// Whether a file or folder can be created with exactly this name. Linux takes
/// every other one; a control character would break the lines that record it.
pub(crate) fn creatable(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains('/') && !name.contains(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::creatable;

    #[test]
    fn a_name_is_creatable_only_as_written() {
        let taken = [
            "Game",
            "My Game.v2",
            "Jardín 庭.fwks",
            ".hidden",
            "CON.txt",
            "a.",
            " a ",
            "a\\b",
            "a:b?c*d<e>f|g\"h",
        ];
        for name in taken {
            assert!(creatable(name), "{name:?}");
        }
        for name in ["", ".", "..", "a/b", "/", "a\0b", "a\tb", "a\nb"] {
            assert!(!creatable(name), "{name:?}");
        }
    }
}
