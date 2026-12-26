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
    "x86_64-unknown-linux-gnu",
];

/// Remove the test folders of `target` and name those that stayed, such as one
/// whose permissions do not let it be emptied. A link is removed, not what it
/// points to.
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
    use std::os::unix::fs::symlink;
    use std::path::{Path, PathBuf};
    use std::{fs, io};

    /// An empty place for one test to write in.
    fn empty(name: &str) -> io::Result<PathBuf> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .join(name);
        match fs::remove_dir_all(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        fs::create_dir_all(&root)?;
        Ok(root)
    }

    #[test]
    fn a_link_goes_and_what_it_points_to_stays() -> io::Result<()> {
        let root = empty("xtask-scratch-link")?;
        let target = root.join("target");
        let outside = root.join("outside");
        fs::create_dir_all(&target)?;
        fs::create_dir_all(&outside)?;
        fs::write(outside.join("file"), "held")?;
        symlink(std::path::absolute(&outside)?, target.join("linked"))?;
        assert_eq!(clear(&target)?, Vec::<String>::new());
        assert!(target.join("linked").symlink_metadata().is_err());
        assert!(outside.join("file").is_file());
        fs::remove_dir_all(&root)
    }

    #[test]
    fn only_the_folders_of_tests_go() -> io::Result<()> {
        let root = empty("xtask-scratch")?;
        let kept = ["debug", "templates", "package", "x86_64-unknown-linux-gnu"];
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
