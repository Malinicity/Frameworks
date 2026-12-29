//! What the system answers about the computer itself, outside any session:
//! the room on a volume and the processes running. Another platform answers
//! these two its own way.

use super::{CloseHandle, Handle, checked};
use crate::Process;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

const PROCESS_SNAPSHOT: u32 = 0x2;
const NO_MORE_FILES: i32 = 18;

/// `PROCESSENTRY32W`.
#[repr(C)]
struct Entry {
    size: u32,
    usage: u32,
    id: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    program: [u16; 260],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDiskFreeSpaceExW(
        folder: *const u16,
        available: *mut u64,
        total: *mut u64,
        free: *mut u64,
    ) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> Handle;
    fn Process32FirstW(snapshot: Handle, entry: *mut Entry) -> i32;
    fn Process32NextW(snapshot: Handle, entry: *mut Entry) -> i32;
}

/// The bytes the volume of `folder`, which exists, has free for this user.
pub fn free_bytes(folder: &Path) -> io::Result<u64> {
    // A share of a network is only taken with the separator at its end.
    let folder = folder.join("");
    let folder: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let (unused, mut available) = (std::ptr::null_mut(), 0);
    // SAFETY: the path is a live buffer that ends in zero; the one number
    // asked for is written to a local, and the others are not asked for.
    checked(unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &raw mut available, unused, unused) })?;
    Ok(available)
}

/// Every process running now.
pub fn processes() -> io::Result<Vec<Process>> {
    // SAFETY: plain integers; the handle is checked below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(PROCESS_SNAPSHOT, 0) };
    if snapshot as isize == -1 {
        return Err(io::Error::last_os_error());
    }
    let found = listed(snapshot);
    // SAFETY: `snapshot` was returned above.
    let _ = unsafe { CloseHandle(snapshot) };
    found
}

fn listed(snapshot: Handle) -> io::Result<Vec<Process>> {
    let mut entry = Entry {
        size: std::mem::size_of::<Entry>() as u32,
        usage: 0,
        id: 0,
        heap: 0,
        module: 0,
        threads: 0,
        parent: 0,
        priority: 0,
        flags: 0,
        program: [0; 260],
    };
    let mut found = Vec::new();
    // SAFETY: `entry` is a live, aligned PROCESSENTRY32W that says its size.
    let mut more = unsafe { Process32FirstW(snapshot, &raw mut entry) };
    while more != 0 {
        let name = entry.program.iter().copied();
        let name: Vec<u16> = name.take_while(|unit| *unit != 0).collect();
        found.push(Process {
            id: entry.id,
            parent: entry.parent,
            program: String::from_utf16_lossy(&name),
        });
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot, &raw mut entry) };
    }
    match io::Error::last_os_error() {
        end if end.raw_os_error() == Some(NO_MORE_FILES) => Ok(found),
        error => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, free_bytes, processes};

    #[test]
    fn the_free_room_of_a_folder_is_told_and_a_missing_folder_refused() -> std::io::Result<()> {
        assert!(free_bytes(&std::env::temp_dir())? > 0);
        let missing = std::env::temp_dir().join("no-such-folder").join("here");
        let missing = free_bytes(&missing).err().map(|error| error.kind());
        assert_eq!(missing, Some(std::io::ErrorKind::NotFound));
        Ok(())
    }

    #[test]
    fn this_process_is_among_those_running() -> std::io::Result<()> {
        assert_eq!(std::mem::size_of::<Entry>(), 568);
        let own = std::process::id();
        let program = std::env::current_exe()?;
        let found = processes()?.into_iter().find(|held| held.id == own);
        let name = found.map(|held| held.program);
        assert_eq!(
            name.as_deref(),
            program.file_name().and_then(|name| name.to_str())
        );
        Ok(())
    }
}
