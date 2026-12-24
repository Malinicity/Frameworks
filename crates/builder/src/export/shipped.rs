//! What the players of a game receive besides what the engine packs: a library
//! that runs on their machines, and the notices of what is linked into it.

use super::{ExportError, refused};
use crate::environment::machine_folders;
use crate::portable;
use crate::store::Profile;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::Path;

/// What the notices of a game are called, after the name of its program.
const NOTICES: &str = ".notices.txt";
const TEXT: &str = include_str!("notices.txt");
/// The licence of the runtime, which is the one of Frameworks too.
const MPL: &str = include_str!("../../../../LICENSE");

/// Write the notices of a game with a Frameworks library beside its program.
pub(super) fn notices(folder: &Path, program: &OsStr) -> io::Result<()> {
    let mut name = program.to_os_string();
    name.push(NOTICES);
    fs::write(folder.join(name), [TEXT, "\n", MPL].concat())
}

/// Refuse a game library that a player's machine could not load, or a Release
/// one that names a folder of this machine.
pub(super) fn admit(library: &[u8], profile: Profile) -> Result<(), ExportError> {
    let Some(needed) = portable::redistributable(library) else {
        return Err(refused(&["Cannot read what the game library imports"]));
    };
    if !needed.is_empty() {
        return Err(refused(&[
            "The game library needs the Visual C++ redistributable, which a player may not \
             have: ",
            &needed.join(", "),
        ]));
    }
    if profile == Profile::Debug {
        return Ok(());
    }
    let lowered = library.to_ascii_lowercase();
    for (folder, _) in machine_folders() {
        let folder = folder.to_string_lossy();
        if portable::names_folder(&lowered, &folder) {
            return Err(refused(&[
                "The Release library of the game names a folder of this machine: ",
                &folder,
            ]));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{MPL, TEXT, admit};
    use crate::store::{APPROVED_LOCK, Profile};

    #[test]
    fn the_notices_name_what_the_approved_lock_links() {
        let mut named = 0;
        for line in TEXT.lines() {
            let Some((name, version)) = line
                .strip_prefix("- ")
                .and_then(|line| line.split_once(' '))
            else {
                continue;
            };
            let version = version
                .split_once(' ')
                .map_or(version, |(version, _)| version);
            let wanted = ["name = \"", name, "\""].concat();
            let mut lines = APPROVED_LOCK.lines();
            assert!(lines.any(|held| held == wanted), "{name}");
            let held = ["version = \"", version, "\""].concat();
            assert_eq!(lines.next(), Some(held.as_str()), "{name}");
            named += 1;
        }
        assert_eq!(named, 5);
        assert!(MPL.starts_with("Mozilla Public License Version 2.0"));
    }

    #[test]
    fn a_library_whose_imports_cannot_be_read_is_refused() {
        assert!(admit(b"library", Profile::Debug).is_err());
    }
}
