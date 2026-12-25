//! What tests leave under the build folder goes once the run that made it
//! passes: each of their games is a whole build of its own, and kept from run
//! to run they filled the disk.

use std::{fs, io, path::Path};

/// The folders Cargo and the tools keep there; any other was made by a test.
const KEPT: [&str; 8] = [
    "debug",
    "release",
    "development",
    "templates",
    "package",
    "doc",
    "rust-analyzer",
    "x86_64-pc-windows-msvc",
];

/// Remove the test folders of `target` and name those that stayed, such as one
/// a running program holds. A link is removed, not what it points to.
pub fn clear(target: &Path) -> io::Result<Vec<String>> {
    let mut stayed = Vec::new();
    for entry in fs::read_dir(target)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // A file is Cargo's mark or a log; a link says it is not a file.
        if entry.file_type()?.is_file() || KEPT.contains(&name.as_str()) {
            continue;
        }
        if fs::remove_dir_all(entry.path()).is_err() {
            stayed.push(name);
        }
    }
    Ok(stayed)
}

#[cfg(test)]
mod tests {
    use super::clear;
    use std::{fs, io, path::Path};

    #[test]
    fn only_the_folders_of_tests_go() -> io::Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/xtask-scratch");
        match fs::remove_dir_all(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let kept = ["debug", "templates", "package"];
        let made = ["editor-delivery", "game-store-debug", "aot-export"];
        for folder in kept.iter().chain(&made) {
            fs::create_dir_all(root.join(folder).join("inner"))?;
            fs::write(root.join(folder).join("inner/file"), "held")?;
        }
        fs::write(root.join("CACHEDIR.TAG"), "Cargo's own")?;
        assert_eq!(clear(&root)?, Vec::<String>::new());
        for folder in kept {
            assert!(root.join(folder).join("inner/file").is_file(), "{folder}");
        }
        for folder in made {
            assert!(!root.join(folder).exists(), "{folder}");
        }
        assert!(root.join("CACHEDIR.TAG").is_file());
        fs::remove_dir_all(&root)
    }
}
