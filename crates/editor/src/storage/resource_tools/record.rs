//! The private record of a batch: what is written down before the first row, and how it is read
//! back. It names every path by its length, so that no character of a name can split it, and it
//! carries what each side held, so that a row can be told from someone else's work.

use crate::storage::{Base, StoreError, classify, nonce};
use builder::Row;
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};

pub(super) const PLAN: &str = "plan";
pub(super) const STATE: &str = "state";
pub(super) const PENDING: &str = "pending";
pub(super) const COMMITTED: &str = "committed";
const HEADER: &[u8] = b"frameworks-resource-intent 2\n";
const FIRST: &str = "frameworks-resource-intent 1";
/// The most one file of a batch, or of its record, can be.
pub(super) const LIMIT: u64 = 256 << 20;
/// The most the copies of one record can hold together.
const TOTAL: u64 = 1 << 30;
const PLAN_LIMIT: u64 = 16 << 20;
const ROWS: u64 = 8192;
const NAME: usize = 32 << 10;

/// A file whose content changes, or that is removed.
pub(super) struct FileRow {
    pub path: String,
    pub before: Vec<u8>,
    pub after: Option<Vec<u8>>,
    /// Which file it was when the batch was prepared. Not recorded: a file put back is another.
    pub identity: Option<(u64, u64)>,
}

/// A file that changes its name.
pub(super) struct MoveRow {
    pub row: Row,
    pub content: Base,
    /// Which file it was; unknown when the batch writes the file before moving it.
    pub identity: Option<(u64, u64)>,
}

pub(super) struct Intent {
    pub files: Vec<FileRow>,
    pub moves: Vec<MoveRow>,
}

/// What a record says, when it can be acted on.
pub(super) enum Read {
    Known(Intent),
    /// Written by an earlier version in a form that cannot be read without guessing.
    Ambiguous,
    /// Whole, but written by another installation or for another project.
    Foreign,
}

fn damaged(error: &io::Error) -> StoreError {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::UnexpectedEof => StoreError::Damaged,
        _ => classify(error),
    }
}

/// The bytes of an ordinary file of at most `limit`; nothing is reserved for a larger one.
pub(super) fn bounded(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let held = file.metadata()?;
    if !held.is_file() || held.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a file is not one that can be held",
        ));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(super) fn written(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn number(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn text(out: &mut Vec<u8>, value: &str) {
    number(out, value.len() as u64);
    out.extend_from_slice(value.as_bytes());
}

fn base(out: &mut Vec<u8>, value: Base) {
    number(out, value.length);
    number(out, value.hash);
}

fn encode(origin: &str, project: &str, intent: &Intent) -> Vec<u8> {
    let mut out = HEADER.to_vec();
    text(&mut out, origin);
    text(&mut out, project);
    number(&mut out, intent.files.len() as u64);
    for held in &intent.files {
        text(&mut out, &held.path);
        base(&mut out, Base::of(&held.before));
        number(&mut out, u64::from(held.after.is_some()));
        if let Some(after) = &held.after {
            base(&mut out, Base::of(after));
        }
    }
    number(&mut out, intent.moves.len() as u64);
    for held in &intent.moves {
        text(&mut out, &held.row.from);
        text(&mut out, &held.row.to);
        number(&mut out, held.row.size);
        number(&mut out, held.row.sum);
        base(&mut out, held.content);
        number(&mut out, u64::from(held.identity.is_some()));
        if let Some((volume, index)) = held.identity {
            number(&mut out, volume);
            number(&mut out, index);
        }
    }
    out
}

/// What is left to read of a record.
struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], StoreError> {
        let (head, rest) = self.0.split_at_checked(length).ok_or(StoreError::Damaged)?;
        self.0 = rest;
        Ok(head)
    }

    fn number(&mut self) -> Result<u64, StoreError> {
        let bytes = self.take(8)?.try_into();
        Ok(u64::from_le_bytes(bytes.map_err(|_| StoreError::Damaged)?))
    }

    fn count(&mut self) -> Result<u64, StoreError> {
        Some(self.number()?)
            .filter(|count| *count <= ROWS)
            .ok_or(StoreError::Damaged)
    }

    fn flag(&mut self) -> Result<bool, StoreError> {
        match self.number()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(StoreError::Damaged),
        }
    }

    fn text(&mut self) -> Result<String, StoreError> {
        let length = usize::try_from(self.number()?).map_err(|_| StoreError::Damaged)?;
        if length > NAME {
            return Err(StoreError::Damaged);
        }
        let bytes = self.take(length)?.to_vec();
        String::from_utf8(bytes).map_err(|_| StoreError::Damaged)
    }

    fn base(&mut self) -> Result<Base, StoreError> {
        Ok(Base {
            length: self.number()?,
            hash: self.number()?,
        })
    }
}

/// A copy of the record, checked against what the plan says it holds.
fn copy(
    dir: &Path,
    name: &str,
    expected: Option<Base>,
    total: &mut u64,
) -> Result<Vec<u8>, StoreError> {
    let bytes = bounded(&dir.join(name), LIMIT).map_err(|error| damaged(&error))?;
    *total += bytes.len() as u64;
    if *total > TOTAL || expected.is_some_and(|expected| Base::of(&bytes) != expected) {
        return Err(StoreError::Damaged);
    }
    Ok(bytes)
}

/// Every path is relative, made of ordinary names, leads through no link, and is said once.
fn once(project: &Path, path: &str, seen: &mut BTreeSet<String>) -> Result<(), StoreError> {
    builder::contained(project, path).map_err(|_| StoreError::Damaged)?;
    if seen.insert(path.to_lowercase()) {
        Ok(())
    } else {
        Err(StoreError::Damaged)
    }
}

fn second(
    dir: &Path,
    root: &Path,
    bytes: &[u8],
    (origin, project): (&str, &str),
) -> Result<Read, StoreError> {
    let mut cursor = Cursor(bytes);
    let written_by = cursor.text()?;
    let written_for = cursor.text()?;
    if written_by != origin || written_for != project {
        return Ok(Read::Foreign);
    }
    let mut intent = Intent {
        files: Vec::new(),
        moves: Vec::new(),
    };
    let (mut total, mut seen) = (0, BTreeSet::new());
    for index in 0..cursor.count()? {
        let path = cursor.text()?;
        once(root, &path, &mut seen)?;
        let before = cursor.base()?;
        let after = if cursor.flag()? {
            Some(cursor.base()?)
        } else {
            None
        };
        let index = index.to_string();
        let before = copy(dir, &[&index, ".before"].concat(), Some(before), &mut total)?;
        let after = match after {
            Some(after) => Some(copy(
                dir,
                &[&index, ".after"].concat(),
                Some(after),
                &mut total,
            )?),
            None => None,
        };
        intent.files.push(FileRow {
            path,
            before,
            after,
            identity: None,
        });
    }
    let (mut from_seen, mut to_seen) = (BTreeSet::new(), BTreeSet::new());
    for _ in 0..cursor.count()? {
        let (from, to) = (cursor.text()?, cursor.text()?);
        once(root, &from, &mut from_seen)?;
        once(root, &to, &mut to_seen)?;
        let row = Row {
            from,
            to,
            size: cursor.number()?,
            sum: cursor.number()?,
        };
        let content = cursor.base()?;
        let identity = if cursor.flag()? {
            Some((cursor.number()?, cursor.number()?))
        } else {
            None
        };
        intent.moves.push(MoveRow {
            row,
            content,
            identity,
        });
    }
    if cursor.0.is_empty() {
        Ok(Read::Known(intent))
    } else {
        Err(StoreError::Damaged)
    }
}

/// A record of the first form: a line per row, its fields between spaces. A move whose line has
/// other than four fields has a space in a name, and where it splits cannot be known.
fn first(dir: &Path, root: &Path, plan: &str) -> Result<Read, StoreError> {
    let mut intent = Intent {
        files: Vec::new(),
        moves: Vec::new(),
    };
    let (mut total, mut seen) = (0, BTreeSet::new());
    let (mut from_seen, mut to_seen) = (BTreeSet::new(), BTreeSet::new());
    for line in plan.lines().skip(2) {
        let (kind, rest) = line.split_once(' ').ok_or(StoreError::Damaged)?;
        match kind {
            "replace" => {
                let (index, path) = rest.split_once(' ').ok_or(StoreError::Damaged)?;
                let index = index.parse::<u64>().map_err(|_| StoreError::Damaged)?;
                if index != intent.files.len() as u64 || index >= ROWS {
                    return Err(StoreError::Damaged);
                }
                once(root, path, &mut seen)?;
                let index = index.to_string();
                intent.files.push(FileRow {
                    path: path.to_owned(),
                    before: copy(dir, &[&index, ".before"].concat(), None, &mut total)?,
                    after: Some(copy(dir, &[&index, ".after"].concat(), None, &mut total)?),
                    identity: None,
                });
            }
            "move" => {
                let fields: Vec<&str> = rest.split(' ').collect();
                let [size, sum, from, to] = fields.as_slice() else {
                    return Ok(Read::Ambiguous);
                };
                let size = size.parse().map_err(|_| StoreError::Damaged)?;
                let sum = sum.parse().map_err(|_| StoreError::Damaged)?;
                once(root, from, &mut from_seen)?;
                once(root, to, &mut to_seen)?;
                intent.moves.push(MoveRow {
                    row: Row {
                        from: (*from).to_owned(),
                        to: (*to).to_owned(),
                        size,
                        sum,
                    },
                    content: Base {
                        length: size,
                        hash: sum,
                    },
                    identity: None,
                });
            }
            _ => return Err(StoreError::Damaged),
        }
    }
    Ok(Read::Known(intent))
}

/// The project a record of the first form was written for.
pub(super) fn first_project(dir: &Path) -> Result<PathBuf, StoreError> {
    let plan = bounded(&dir.join(PLAN), PLAN_LIMIT).map_err(|error| damaged(&error))?;
    let plan = String::from_utf8(plan).map_err(|_| StoreError::Damaged)?;
    let mut lines = plan.lines();
    if lines.next() != Some(FIRST) {
        return Err(StoreError::Damaged);
    }
    let project = lines.next().and_then(|line| line.strip_prefix("project "));
    project.map(PathBuf::from).ok_or(StoreError::Damaged)
}

/// Read the record in `dir`, written by `origin` for `project`, whose files are under `root`.
pub(super) fn read(dir: &Path, root: &Path, named: (&str, &str)) -> Result<Read, StoreError> {
    let plan = bounded(&dir.join(PLAN), PLAN_LIMIT).map_err(|error| damaged(&error))?;
    if let Some(bytes) = plan.strip_prefix(HEADER) {
        return second(dir, root, bytes, named);
    }
    let plan = String::from_utf8(plan).map_err(|_| StoreError::Damaged)?;
    if plan.lines().next() == Some(FIRST) {
        first(dir, root, &plan)
    } else {
        Err(StoreError::Damaged)
    }
}

/// Make the record whole in a private folder and give it its name in one rename, which never
/// takes the place of an earlier record.
pub(super) fn publish(
    (folder, key): (&Path, &str),
    (origin, project): (&str, &str),
    intent: &Intent,
) -> io::Result<PathBuf> {
    let staged = folder.join([key, ".staging-", &nonce().to_string()].concat());
    fs::create_dir(&staged)?;
    for (index, held) in intent.files.iter().enumerate() {
        let index = index.to_string();
        written(&staged.join([&index, ".before"].concat()), &held.before)?;
        if let Some(after) = &held.after {
            written(&staged.join([&index, ".after"].concat()), after)?;
        }
    }
    written(&staged.join(PLAN), &encode(origin, project, intent))?;
    written(&staged.join(STATE), PENDING.as_bytes())?;
    let dir = folder.join([key, ".batch"].concat());
    if dir.try_exists()? {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists));
    }
    fs::rename(&staged, &dir)?;
    Ok(dir)
}

/// Say that every row was done: the marker is replaced whole and never taken away first.
pub(super) fn commit(dir: &Path) -> io::Result<()> {
    let staged = dir.join([STATE, ".", &nonce().to_string()].concat());
    written(&staged, COMMITTED.as_bytes())?;
    fs::rename(&staged, dir.join(STATE))
}
