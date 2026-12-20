//! Putting an exported game where it goes. Only files an earlier export of
//! Frameworks is known to have written are replaced, and either every file
//! takes its place or all is as it was.

mod journal;

pub(super) use journal::recover;

use super::{ExportError, LIBRARY, refused};
use crate::{manifest, paths};
use compiler::Fnv;
use journal::Journal;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

const HEADER: &str = "frameworks-export 1";
const RECORD: &str = ".frameworks-export";
const BACKUPS: &str = ".previous";
const RECORD_LIMIT: u64 = 16 << 20;

/// The folder a game is made in, beside where it goes. It is removed with what
/// is left in it, unless it holds the only copy of something.
pub(super) struct Staged {
    pub(super) path: PathBuf,
    retain: bool,
    made: Vec<PathBuf>,
}

impl Drop for Staged {
    fn drop(&mut self) {
        // What cannot be removed stays in a folder that says what it is.
        if !self.retain {
            // No path is no stage yet.
            match fs::remove_dir_all(&self.path) {
                Ok(()) | Err(_) => {}
            }
            // Only those still empty go: a folder that holds a game stays.
            for folder in &self.made {
                match fs::remove_dir(folder) {
                    Ok(()) | Err(_) => {}
                }
            }
        }
    }
}

impl Staged {
    pub(super) fn beside(folder: &Path) -> Result<Self, ExportError> {
        let made = folder.ancestors();
        let made = made.take_while(|held| !held.as_os_str().is_empty() && !held.exists());
        let made = made.map(Path::to_path_buf).collect();
        // The guard comes first: what was made goes if the rest fails.
        let mut staged = Self {
            path: PathBuf::new(),
            retain: false,
            made,
        };
        fs::create_dir_all(folder)?;
        let path = paths::sibling(&folder.join(RECORD))?;
        paths::create_dir(&path)?;
        staged.path = path;
        Ok(staged)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Stamp {
    size: u64,
    sum: u64,
}

/// What `path` holds, or `None` when nothing is there. Anything that is not a
/// plain file is refused.
fn stamp(path: &Path) -> io::Result<Option<Stamp>> {
    if !paths::present(path)? {
        return Ok(None);
    }
    paths::ordinary(path, false)?;
    let mut file = fs::File::open(path)?;
    let mut sum = Fnv::new();
    let mut size = 0;
    let mut chunk = vec![0; 1 << 16];
    loop {
        let read = file.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        let held = chunk.get(..read).ok_or(io::ErrorKind::InvalidData)?;
        sum.feed(held);
        size += read as u64;
    }
    Ok(Some(Stamp {
        size,
        sum: sum.finish(),
    }))
}

/// One name of the game: what is there now and what is to be.
struct Entry {
    relative: PathBuf,
    before: Option<Stamp>,
    after: Option<Stamp>,
}

/// The name of `relative` as two writers of it would agree on: the system
/// takes no notice of case.
fn folded(relative: &Path) -> String {
    let parts = relative.components();
    let parts: Vec<_> = parts
        .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    parts.join("/")
}

/// The name a record gives a file, or why it cannot be one.
fn written(relative: &Path) -> Result<String, ExportError> {
    paths::plain(relative)?;
    let parts = relative.components().map(|part| match part {
        Component::Normal(name) => name.to_str(),
        _ => None,
    });
    let parts: Option<Vec<_>> = parts.collect();
    let parts = parts.ok_or_else(|| refused(&["A file of the game has no readable name"]))?;
    let text = parts.join("/");
    let kept = |part: &&str| part.eq_ignore_ascii_case(BACKUPS) || part.ends_with(RECORD);
    if parts.iter().any(kept) {
        return Err(refused(&[
            "The game has a file with a reserved name: ",
            &text,
        ]));
    }
    Ok(text)
}

/// What an earlier export wrote, from its record.
fn recorded(bytes: &[u8], output: &str) -> Option<BTreeMap<String, (PathBuf, Stamp)>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.strip_suffix('\n')?.split('\n');
    if lines.next()? != HEADER {
        return None;
    }
    let mut held = BTreeMap::new();
    for line in lines {
        let mut fields = line.split('\t');
        let name = fields.next()?;
        let size = fields.next()?.parse().ok()?;
        let sum = manifest::digits(fields.next()?)?;
        let relative: PathBuf = name.split('/').collect();
        if fields.next().is_some() || written(&relative).ok()? != name {
            return None;
        }
        let entry = (relative.clone(), Stamp { size, sum });
        if held.insert(folded(&relative), entry).is_some() {
            return None;
        }
    }
    held.contains_key(&output.to_lowercase()).then_some(held)
}

/// Every folder above `relative` under `target` is one, not a link elsewhere.
fn above(target: &Path, relative: &Path) -> Result<(), ExportError> {
    let mut held = target.to_path_buf();
    let mut parts = relative.components().peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            break;
        }
        held.push(part);
        if paths::present(&held)? {
            paths::ordinary(&held, true)?;
        }
    }
    Ok(())
}

/// A path as its author writes it.
pub(super) fn named(path: &Path) -> String {
    let plain = paths::presentation(path.to_path_buf());
    plain.to_string_lossy().into_owned()
}

fn taken(path: &Path) -> ExportError {
    refused(&[
        &named(path),
        " was not written by an earlier export here, or changed since. Export to another place.",
    ])
}

/// No library of Frameworks that neither export knows is beside the files.
fn alone(target: &Path, known: &BTreeSet<String>) -> Result<(), ExportError> {
    let folders = known.iter().map(|name| match name.rsplit_once('/') {
        Some((folder, _)) => folder,
        None => "",
    });
    for folder in folders.collect::<BTreeSet<_>>() {
        let path = target.join(folder);
        if !paths::present(&path)? {
            continue;
        }
        for entry in fs::read_dir(&path)? {
            let name = entry?.file_name().to_string_lossy().to_lowercase();
            let at = match folder {
                "" => name.clone(),
                _ => [folder, "/", &name].concat(),
            };
            if name.starts_with(LIBRARY) && name.ends_with(".dll") && !known.contains(&at) {
                return Err(refused(&[
                    "Another Frameworks library is in that folder: ",
                    &at,
                    ". Export to another place.",
                ]));
            }
        }
    }
    Ok(())
}

/// What publishing `files` of the stage in `target` changes, the record of the
/// export last.
fn plan(
    staged: &Path,
    target: &Path,
    (output, replace): (&str, bool),
    files: &[PathBuf],
) -> Result<Vec<Entry>, ExportError> {
    let record = PathBuf::from([output, RECORD].concat());
    let record_path = target.join(&record);
    let said = paths::read(&record_path, RECORD_LIMIT)?;
    let mut owned = match &said {
        Some(bytes) => recorded(bytes, output).ok_or_else(|| taken(&record_path))?,
        None => BTreeMap::new(),
    };
    // What is there may be replaced when it is as the earlier export left it.
    let admitted = |relative: &Path, old: Option<Stamp>| {
        above(target, relative)?;
        let to = target.join(relative);
        if !paths::present(&to)? {
            return Ok(None);
        }
        if !replace {
            return Err(ExportError::Present(to));
        }
        match stamp(&to).map_err(|_| taken(&to))? {
            Some(now) if Some(now) == old => Ok(Some(now)),
            _ => Err(taken(&to)),
        }
    };
    let mut entries = Vec::new();
    let mut lines = Vec::new();
    let mut known = BTreeSet::new();
    for file in files {
        let name = written(file)?;
        if !known.insert(folded(file)) {
            return Err(refused(&["The game has two files called ", &name]));
        }
        let after = stamp(&staged.join(file))?;
        let after = after.ok_or_else(|| refused(&["The export lost ", &name]))?;
        lines.push([name, after.size.to_string(), manifest::hex(after.sum)].join("\t"));
        let old = owned.remove(&folded(file)).map(|(_, stamp)| stamp);
        entries.push(Entry {
            relative: file.clone(),
            before: admitted(file, old)?,
            after: Some(after),
        });
    }
    for (name, (relative, old)) in owned {
        known.insert(name);
        if let Some(before) = admitted(&relative, Some(old))? {
            entries.push(Entry {
                relative,
                before: Some(before),
                after: None,
            });
        }
    }
    alone(target, &known)?;
    lines.sort_unstable();
    let text = [HEADER, "\n", &lines.join("\n"), "\n"].concat();
    paths::new_file(&staged.join(&record), text.as_bytes())?;
    let old = match &said {
        Some(_) => stamp(&record_path)?,
        None => None,
    };
    entries.push(Entry {
        before: admitted(&record, old)?,
        after: stamp(&staged.join(&record))?,
        relative: record,
    });
    Ok(entries)
}

/// How far the publication of one entry went.
struct Moved<'e> {
    entry: &'e Entry,
    saved: bool,
    published: bool,
}

/// Move every entry, noting in `ledger` what was done before it can fail.
fn apply<'e>(
    staged: &Path,
    target: &Path,
    entries: &'e [Entry],
    ledger: &mut Vec<Moved<'e>>,
    step: &dyn Fn(&Path) -> io::Result<()>,
) -> Result<(), ExportError> {
    let aside = staged.join(BACKUPS);
    paths::create_dir(&aside)?;
    for entry in entries {
        let to = target.join(&entry.relative);
        above(target, &entry.relative)?;
        if stamp(&to)? != entry.before {
            return Err(taken(&to));
        }
        ledger.push(Moved {
            entry,
            saved: false,
            published: false,
        });
        let at = ledger.len() - 1;
        if entry.before.is_some() {
            let backup = aside.join(&entry.relative);
            if let Some(folder) = backup.parent() {
                fs::create_dir_all(folder)?;
            }
            if paths::present(&backup)? {
                return Err(taken(&backup));
            }
            paths::rename(&to, &backup)?;
            if let Some(held) = ledger.get_mut(at) {
                held.saved = true;
            }
            step(&to)?;
        }
        if entry.after.is_some() {
            if let Some(folder) = to.parent() {
                fs::create_dir_all(folder)?;
            }
            // A link fails where something appeared; it never writes over it.
            paths::hard_link(&staged.join(&entry.relative), &to)?;
            if let Some(held) = ledger.get_mut(at) {
                held.published = true;
            }
            step(&to)?;
        }
    }
    for entry in entries {
        if stamp(&target.join(&entry.relative))? != entry.after {
            return Err(taken(&target.join(&entry.relative)));
        }
    }
    Ok(())
}

/// Whether `to` is the link to `staged` that publishing it makes.
fn linked(staged: &Path, to: &Path) -> io::Result<bool> {
    if !paths::present(staged)? {
        return Ok(false);
    }
    paths::names(to, &fs::File::open(staged)?)
}

/// Put back what `ledger` says was done. What cannot be is told, and its copy
/// stays.
fn undo(staged: &Path, target: &Path, ledger: &[Moved<'_>], made: &[PathBuf]) -> Vec<String> {
    let mut left = Vec::new();
    for held in ledger.iter().rev() {
        let to = target.join(&held.entry.relative);
        let name = named(&to);
        if held.published {
            let linked = linked(&staged.join(&held.entry.relative), &to);
            let ours = matches!(stamp(&to), Ok(now) if now == held.entry.after)
                && matches!(linked, Ok(true));
            if !ours || fs::remove_file(&to).is_err() {
                left.push(["not removed: ", &name].concat());
                continue;
            }
        }
        if held.saved {
            let backup = staged.join(BACKUPS).join(&held.entry.relative);
            // Never over what another writer put there meanwhile.
            if paths::hard_link(&backup, &to).is_err() {
                let kept = named(&backup);
                left.push(["not restored: ", &name, " (kept at ", &kept, ")"].concat());
            }
        }
    }
    for folder in made {
        let path = target.join(folder);
        match fs::remove_dir(&path) {
            Ok(()) => {}
            // Gone already, or it holds what another put there.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) if error.kind() == io::ErrorKind::DirectoryNotEmpty => {}
            Err(_) => left.push(["not removed: ", &named(&path)].concat()),
        }
    }
    left
}

/// Publish `files` of the stage in `target`. `confirm` is asked before the
/// first file is touched and, with all in place, before the files that were
/// there are let go of. `step` follows each real move.
pub(super) fn publish(
    stage: &mut Staged,
    target: &Path,
    (output, replace): (&OsStr, bool),
    files: &[PathBuf],
    confirm: &dyn Fn(bool) -> Result<(), ExportError>,
    step: &dyn Fn(&Path) -> io::Result<()>,
) -> Result<(), ExportError> {
    let output = output
        .to_str()
        .ok_or_else(|| refused(&["Choose a file name that can be written down"]))?;
    let held = journal::hold(target)?;
    let _held = held.ok_or_else(|| refused(&["Another export is writing into that folder"]))?;
    // One that was cut off since this one began is put back first.
    journal::put_back_all(target)?;
    let entries = plan(&stage.path, target, (output, replace), files)?;
    confirm(false)?;
    let folders = journal::missing(target, &entries)?;
    let mut journal = Journal::open(&stage.path, &entries, &folders)?;
    stage.retain = true;
    let mut ledger = Vec::new();
    let done = apply(&stage.path, target, &entries, &mut ledger, step);
    let done = done.and_then(|()| confirm(true));
    let Err(why) = done.and_then(|()| journal.close()) else {
        stage.retain = false;
        return Ok(());
    };
    let left = undo(&stage.path, target, &ledger, &folders);
    if left.is_empty() {
        journal.close()?;
        stage.retain = false;
        return Err(why);
    }
    Err(refused(&[
        &why.to_string(),
        "\nWhat was there before is kept in ",
        &named(&stage.path),
        "\n",
        &left.join("\n"),
    ]))
}
