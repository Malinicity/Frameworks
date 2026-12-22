//! What Windows takes as the name of one file or folder, exactly as written.

const RESERVED: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
/// Stems that Windows resolves to devices, whatever extension follows them.
const DEVICES: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "com¹", "com²", "com³", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8",
    "lpt9", "lpt¹", "lpt²", "lpt³",
];

/// Whether the filesystem would create a file or folder with exactly this name.
pub(crate) fn creatable(name: &str) -> bool {
    let stem = match name.split_once('.') {
        Some((stem, _)) => stem,
        None => name,
    };
    !name.is_empty()
        && !name.contains(RESERVED)
        && !name.contains(char::is_control)
        && !name.ends_with(['.', ' '])
        && !name.starts_with(' ')
        && !DEVICES
            .iter()
            .any(|device| stem.trim_end().eq_ignore_ascii_case(device))
}

#[cfg(test)]
mod tests {
    use super::creatable;

    #[test]
    fn a_name_is_creatable_only_as_written() {
        for name in ["Game", "My Game.v2", "Jardín 庭.fwks", ".hidden", "console"] {
            assert!(creatable(name), "{name}");
        }
        let refused = [
            "", ".", "..", " a", "a ", "a.", "a/b", "a\\b", "a:b", "a\"b", "a?b", "a*b", "a<b",
            "a>b", "a|b", "a\0b", "a\tb", "CON.txt", "NUL", "nul .log", "COM1", "lpt9.a.b",
        ];
        for name in refused {
            assert!(!creatable(name), "{name:?}");
        }
    }
}
