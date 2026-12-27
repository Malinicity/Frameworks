//! The one installer file: the editor program, then every other file of the
//! package, then an index of them. `xtask` writes it and the editor reads it,
//! both from this source.
//!
//! `program | files | index | index length u64 | program length u64 | mark`

// Each of the two programs that include this uses its own half.
#![cfg_attr(not(test), allow(dead_code))]

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::FileExt;
use std::path::{Component, Path, PathBuf};

const MARK: [u8; 16] = *b"frameworks-setup";
const TRAILER: u64 = 8 + 8 + MARK.len() as u64;
/// No index of a package is near this long.
const LONGEST_INDEX: u64 = 1 << 20;

/// Whether `path` names something below the folder it is joined to.
pub(crate) fn contained(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\n', '\r', '\t', '\0'])
        && path.split('/').all(|part| !part.is_empty() && part != ".")
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn broken() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "the installer file is damaged")
}

/// One file the installer carries.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Entry {
    /// From the installation folder, with `/`.
    pub path: String,
    pub executable: bool,
    offset: u64,
    len: u64,
}

#[derive(Debug)]
pub(crate) struct Payload {
    file: File,
    entries: Vec<Entry>,
}

fn number(file: &File, at: u64) -> io::Result<u64> {
    let mut held = [0; 8];
    file.read_exact_at(&mut held, at)?;
    Ok(u64::from_le_bytes(held))
}

/// The entries of an index of a file whose program ends at `program` and whose
/// files end at `end`.
fn entries(index: &str, program: u64, end: u64) -> Option<Vec<Entry>> {
    let mut offset = program;
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for line in index.lines() {
        let mut words = line.splitn(3, ' ');
        let (kind, len, path) = (words.next()?, words.next()?, words.next()?);
        let len: u64 = len.parse().ok()?;
        if !contained(path) || !seen.insert(path) {
            return None;
        }
        let (executable, at) = match kind {
            "p" if len == program => (true, 0),
            "x" | "f" => {
                let at = offset;
                offset = offset.checked_add(len)?;
                (kind == "x", at)
            }
            _ => return None,
        };
        found.push(Entry {
            path: path.to_owned(),
            executable,
            offset: at,
            len,
        });
    }
    (offset == end).then_some(found)
}

impl Payload {
    /// What the program at `path` carries, if it is an installer at all.
    pub(crate) fn open(path: &Path) -> io::Result<Option<Self>> {
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        let Some(trailer) = size.checked_sub(TRAILER) else {
            return Ok(None);
        };
        let mut mark = [0; MARK.len()];
        file.read_exact_at(&mut mark, trailer + 16)?;
        if mark != MARK {
            return Ok(None);
        }
        let index = number(&file, trailer)?;
        let program = number(&file, trailer + 8)?;
        let end = trailer.checked_sub(index).ok_or_else(broken)?;
        if index > LONGEST_INDEX || program > end {
            return Err(broken());
        }
        let mut held = vec![0; usize::try_from(index).map_err(|_| broken())?];
        file.read_exact_at(&mut held, end)?;
        let held = String::from_utf8(held).map_err(|_| broken())?;
        let entries = entries(&held, program, end).ok_or_else(broken)?;
        Ok(Some(Self { file, entries }))
    }

    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Write the bytes of `entry` to `out`.
    pub(crate) fn copy(&self, entry: &Entry, out: &mut dyn Write) -> io::Result<()> {
        let mut buffer = vec![0; 1 << 16];
        let mut at = entry.offset;
        let end = entry.offset + entry.len;
        while at < end {
            let left = (end - at).min(buffer.len() as u64);
            let part = usize::try_from(left).map_err(|_| broken())?;
            let part = buffer.get_mut(..part).ok_or_else(broken)?;
            self.file.read_exact_at(part, at)?;
            out.write_all(part)?;
            at += part.len() as u64;
        }
        Ok(())
    }

    /// The text of the file at `path`, if the installer carries it.
    pub(crate) fn text(&self, path: &str) -> Option<String> {
        let entry = self.entries.iter().find(|entry| entry.path == path)?;
        let mut held = Vec::new();
        self.copy(entry, &mut held).ok()?;
        String::from_utf8(held).ok()
    }
}

/// A file to put after the program.
#[derive(Debug)]
pub(crate) struct Source {
    pub path: String,
    pub from: PathBuf,
    pub executable: bool,
}

/// Write the installer at `out`: the `program`, which is installed as `name`,
/// and then `files`.
pub(crate) fn write(out: &Path, program: &Path, name: &str, files: &[Source]) -> io::Result<()> {
    let mut held = File::create(out)?;
    let program_len = io::copy(&mut File::open(program)?, &mut held)?;
    let mut index = ["p ", &program_len.to_string(), " ", name, "\n"].concat();
    for file in files {
        if !contained(&file.path) || file.path == name {
            let why = ["a file of the package cannot be named ", &file.path].concat();
            return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
        }
        let mut from = File::open(&file.from)?.take(u64::MAX);
        let len = io::copy(&mut from, &mut held)?;
        let kind = if file.executable { "x " } else { "f " };
        index.extend([kind, &len.to_string(), " ", &file.path, "\n"]);
    }
    held.write_all(index.as_bytes())?;
    held.write_all(&(index.len() as u64).to_le_bytes())?;
    held.write_all(&program_len.to_le_bytes())?;
    held.write_all(&MARK)?;
    held.sync_all()?;
    drop(held);
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    fs::set_permissions(out, mode)
}

#[cfg(test)]
mod tests {
    use super::{Payload, Source, contained, write};
    use std::fs;
    use std::path::PathBuf;

    fn folder(name: &str) -> std::io::Result<PathBuf> {
        let id = std::process::id().to_string();
        let held = std::env::temp_dir().join(["frameworks-payload-", name, "-", &id].concat());
        _ = fs::remove_dir_all(&held);
        fs::create_dir_all(&held)?;
        Ok(held)
    }

    #[test]
    fn what_is_written_after_the_program_is_read_back_whole()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = folder("round")?;
        let program = root.join("program");
        fs::write(&program, "the program")?;
        let manual = root.join("page");
        let large = vec![7_u8; 200_000];
        fs::write(&manual, &large)?;
        let out = root.join("setup");
        let files = [Source {
            path: String::from("docs/manual/index.html"),
            from: manual,
            executable: false,
        }];
        write(&out, &program, "editor", &files)?;

        assert!(Payload::open(&program)?.is_none());
        let held = Payload::open(&out)?.ok_or("no payload")?;
        assert_eq!(held.text("editor").as_deref(), Some("the program"));
        let [first, second] = held.entries() else {
            return Err("two entries".into());
        };
        assert!(first.executable && !second.executable);
        let mut read = Vec::new();
        held.copy(second, &mut read)?;
        assert_eq!(read, large);

        // A byte less is a damaged file, never another content.
        let mut bytes = fs::read(&out)?;
        bytes.remove(15);
        fs::write(&out, bytes)?;
        assert!(Payload::open(&out).is_err());
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn a_path_that_leaves_its_folder_is_not_one_of_the_installer() {
        assert!(contained("docs/manual/a.html"));
        for bad in [
            "",
            "/etc/passwd",
            "../a",
            "a/../b",
            "a//b",
            "./a",
            "a\nb",
            "a/",
        ] {
            assert!(!contained(bad), "{bad}");
        }
    }
}
