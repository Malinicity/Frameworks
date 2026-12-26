//! What the system answers about the computer itself, outside any session:
//! the room on a volume and the processes running.

use crate::Process;
use std::ffi::CString;
use std::io;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// The bytes the volume of `folder`, which exists, has free for this user.
pub fn free_bytes(folder: &Path) -> io::Result<u64> {
    let folder = CString::new(folder.as_os_str().as_bytes())
        .map_err(|held| io::Error::new(io::ErrorKind::InvalidInput, held))?;
    let mut volume = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `folder` is a live string that ends in zero, and `volume` is a
    // live local with the layout the call writes.
    let status = unsafe { libc::statvfs(folder.as_ptr(), volume.as_mut_ptr()) };
    if status != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call succeeded, so it filled the whole structure.
    let volume = unsafe { volume.assume_init() };
    Ok(volume.f_bavail.saturating_mul(volume.f_frsize))
}

/// Every process running now, those that ended and were not yet reaped
/// included. One that ends meanwhile, or that the system hides from this
/// user, is left out.
pub fn processes() -> io::Result<Vec<Process>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc")? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|name| name.parse().ok()) else {
            continue;
        };
        let folder = entry.path();
        let stat = match std::fs::read(folder.join("stat")) {
            Ok(stat) => stat,
            Err(error) if gone(&error) => continue,
            Err(error) => return Err(error),
        };
        let Some((parent, short)) = parent_and_name(&stat) else {
            let why = "a process status that cannot be read";
            return Err(io::Error::new(io::ErrorKind::InvalidData, why));
        };
        // The name in the status is cut at 15 bytes. The program's own file
        // says it whole, when this user may ask for it.
        let program = match std::fs::read_link(folder.join("exe")) {
            Ok(path) => file_name(&path).map_or(short, String::from),
            Err(_) => short,
        };
        found.push(Process {
            id,
            parent,
            program,
        });
    }
    Ok(found)
}

fn gone(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
    ) || error.raw_os_error() == Some(libc::ESRCH)
}

/// The file name of a program, without the mark the system adds to one whose
/// file was removed.
fn file_name(path: &Path) -> Option<&str> {
    let name = path.file_name()?.to_str()?;
    Some(name.strip_suffix(" (deleted)").map_or(name, |held| held))
}

/// The parent and the short name in the text of `/proc/<id>/stat`. The name is
/// between parentheses and may itself hold any of them.
fn parent_and_name(stat: &[u8]) -> Option<(u32, String)> {
    let open = stat.iter().position(|byte| *byte == b'(')?;
    let close = stat.iter().rposition(|byte| *byte == b')')?;
    let name = String::from_utf8_lossy(stat.get(open + 1..close)?).into_owned();
    let rest = std::str::from_utf8(stat.get(close + 1..)?).ok()?;
    // The state comes first, then the parent.
    let parent = rest.split_ascii_whitespace().nth(1)?.parse().ok()?;
    Some((parent, name))
}

#[cfg(test)]
mod tests {
    use super::{file_name, free_bytes, parent_and_name, processes};
    use std::io;
    use std::path::Path;

    #[test]
    fn this_process_is_among_those_running() -> io::Result<()> {
        let own = std::process::id();
        let program = std::env::current_exe()?;
        let found = processes()?.into_iter().find(|held| held.id == own);
        let found = found.map(|held| (held.parent, held.program));
        let name = program.file_name().and_then(|name| name.to_str());
        let expected = name.map(|name| (std::os::unix::process::parent_id(), String::from(name)));
        assert_eq!(found, expected);
        Ok(())
    }

    #[test]
    fn a_name_with_parentheses_does_not_move_the_parent() {
        let found = parent_and_name(b"12 (a) (b) c) S 7 12 12 0");
        assert_eq!(found, Some((7, String::from("a) (b) c"))));
        assert_eq!(parent_and_name(b"12 nothing"), None);
    }

    #[test]
    fn a_removed_program_keeps_its_name() {
        let found = file_name(Path::new("/tmp/game (deleted)"));
        assert_eq!(found, Some("game"));
    }

    #[test]
    fn the_free_room_of_a_folder_is_told_and_a_missing_folder_refused() -> io::Result<()> {
        assert!(free_bytes(&std::env::temp_dir())? > 0);
        let missing = free_bytes(Path::new("/nothing/here"));
        let missing = missing.err().map(|error| error.kind());
        assert_eq!(missing, Some(io::ErrorKind::NotFound));
        Ok(())
    }
}
