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
    let Some(found) = portable::unportable(library) else {
        return Err(refused(&["Cannot read what the game library needs"]));
    };
    if !found.is_empty() {
        return Err(refused(&[
            "The game library would not load on the machine of a player: ",
            &found.join("; "),
        ]));
    }
    if profile == Profile::Debug {
        return Ok(());
    }
    for (folder, _) in machine_folders() {
        let folder = folder.to_string_lossy();
        if portable::names_folder(library, &folder) {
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
    use crate::portable::tests::Elf;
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
    fn a_library_whose_needs_cannot_be_read_is_refused() {
        assert!(admit(b"library", Profile::Debug).is_err());
    }

    #[test]
    fn a_library_a_player_cannot_load_or_one_naming_this_machine_is_refused()
    -> Result<(), std::env::VarError> {
        let home = std::env::var("HOME")?;
        let system = Elf {
            needed: &["libc.so.6"],
            ..Elf::default()
        };
        let foreign = Elf {
            needed: &["libfoo.so.1"],
            ..Elf::default()
        };
        assert!(admit(&system.bytes(), Profile::Release).is_ok());
        assert!(admit(&foreign.bytes(), Profile::Debug).is_err());
        // The folder of the user, held in the bytes of the program.
        let mut named = system.bytes();
        named.extend_from_slice(home.as_bytes());
        assert!(!home.is_empty());
        assert!(admit(&named, Profile::Release).is_err());
        assert!(admit(&named, Profile::Debug).is_ok());
        Ok(())
    }
}
