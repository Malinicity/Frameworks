//! Room on the volumes authoring writes to.

use crate::run::{Failure, capture};
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Every file system drive and its free bytes, one per line. Nothing of the
/// machine or the user is put into it.
const QUERY: &str =
    "Get-PSDrive -PSProvider FileSystem | ForEach-Object { $_.Name + [char]9 + $_.Free }";

/// The letter of the volume an absolute Windows path is on.
fn letter(path: &Path) -> Option<char> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            Some(char::from(letter).to_ascii_uppercase())
        }
        _ => None,
    }
}

/// The free bytes the volume table gives the volume of `path`.
pub(super) fn free(told: &str, path: &Path) -> Option<u64> {
    let wanted = letter(path)?;
    told.lines().find_map(|line| {
        let (name, free) = line.split_once('\t')?;
        let mut letters = name.trim().chars();
        let held = letters.next()?.to_ascii_uppercase();
        if letters.next().is_some() || held != wanted {
            return None;
        }
        free.trim().parse().ok()
    })
}

/// The volume table of this moment.
pub(super) fn volumes(system: &Path, cancel: &AtomicBool) -> Result<String, Failure> {
    let program: PathBuf = system.join("WindowsPowerShell\\v1.0\\powershell.exe");
    let mut command = Command::new(program);
    command.args(["-NoProfile", "-NonInteractive", "-Command", QUERY]);
    let answer = capture(command, cancel, Duration::from_secs(60))?;
    if !answer.success {
        return Err(std::io::Error::other("the volumes could not be listed").into());
    }
    Ok(answer.stdout)
}
