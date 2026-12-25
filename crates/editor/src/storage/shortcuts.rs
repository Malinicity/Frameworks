//! The keyboard shortcuts this person changed, in their state folder. What
//! the names and chords mean is the caller's; a file that is not taken is
//! left as it is.

use super::{Base, Disk, Expect, Fs as _, StoreError, disk, observe, publish_state};
use std::path::{Path, PathBuf};

const KIND: &str = "frameworks-shortcuts ";
const HEAD: &str = "frameworks-shortcuts 1";
const MAX_BYTES: usize = 64 * 1024;
/// No chord. A chord can be "-", so this is a word no key is written as.
const NONE: &str = "none";

/// One command with its two chords, as written.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Line {
    pub command: String,
    pub chords: [Option<String>; 2],
}

/// Why the file was not taken or not written.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refused {
    /// Another version wrote it.
    Version,
    Damaged,
    Read(StoreError),
    Write(StoreError),
}

impl Refused {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Version => "The keyboard shortcuts file is of another version · it was kept",
            Self::Damaged => {
                "The keyboard shortcuts file is damaged or names what is unknown · it was kept"
            }
            Self::Read(_) => "The keyboard shortcuts file could not be read · it was kept",
            Self::Write(StoreError::Changed | StoreError::Exists) => {
                "Another editor changed the keyboard shortcuts file · try again"
            }
            Self::Write(error) => error.message(),
        }
    }
}

/// Where they are kept: beside the preferences.
pub fn file(preferences: &Path) -> PathBuf {
    preferences.with_file_name("keyboard-shortcuts.txt")
}

fn parse(bytes: &[u8]) -> Result<Vec<Line>, Refused> {
    let text = std::str::from_utf8(bytes).map_err(|_| Refused::Damaged)?;
    let mut lines = text.lines();
    match lines.next() {
        Some(HEAD) => {}
        Some(other) if other.starts_with(KIND) => return Err(Refused::Version),
        _ => return Err(Refused::Damaged),
    }
    // A line without its end may be cut short.
    if !text.ends_with('\n') {
        return Err(Refused::Damaged);
    }
    let chord = |text: &str| (text != NONE).then(|| text.to_owned());
    lines
        .map(|line| {
            let mut fields = line.split('\t');
            let command = fields.next()?.to_owned();
            let chords = [chord(fields.next()?), chord(fields.next()?)];
            fields.next().is_none().then_some(Line { command, chords })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(Refused::Damaged)
}

/// The changes and what a write over them must still find. No file is none.
pub fn read(file: &Path) -> Result<(Vec<Line>, Expect), Refused> {
    match Disk.read(file, MAX_BYTES) {
        Ok(bytes) => Ok((parse(&bytes)?, Expect::Matches(Base::of(&bytes)))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok((Vec::new(), Expect::Absent))
        }
        Err(error) => Err(Refused::Read(disk::classify(&error))),
    }
}

pub fn write(file: &Path, lines: &[Line], expect: Expect) -> Result<(), Refused> {
    let mut text = [HEAD, "\n"].concat();
    for line in lines {
        let [first, other] = &line.chords;
        let first = first.as_deref().map_or(NONE, |chord| chord);
        let other = other.as_deref().map_or(NONE, |chord| chord);
        text.extend([&line.command, "\t", first, "\t", other, "\n"]);
    }
    publish_state(file, text.as_bytes(), expect)
        .map(|_| ())
        .map_err(Refused::Write)
}

/// Put an empty list over whatever is there. Only for a user who asked to.
pub fn reset(file: &Path) -> Result<(), Refused> {
    let expect = observe(&Disk, file).map_err(Refused::Read)?;
    write(file, &[], expect)
}
