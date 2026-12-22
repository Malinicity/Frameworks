//! Publishing what a tool proposed, and taking it back. A batch is files that hold other bytes
//! and files that change their names, done in the order of the plan. Before the first row is done
//! the whole plan is written under the state of Frameworks, with the bytes of both sides, so that
//! an interruption can be told from a finished batch and put back. Nothing here claims that the
//! file system does it atomically: a row is checked before and after it is done, and what cannot
//! be settled is left as it is, with the copies, for the author.

use builder::{Replace, Row};
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

const FOLDER: &str = "resource-intent";
const PLAN: &str = "plan";
const STATE: &str = "state";
const PENDING: &str = "pending";
const COMMITTED: &str = "committed";
const LIMIT: usize = 256 << 20;
/// What the author is told when the state of the files cannot be settled.
pub const RECOVERY: &str = "Recovery required";

/// What a tool proposed, as this editor keeps and applies it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Batch {
    pub files: Vec<Replace>,
    /// The files that move, with those beside each, and the primary ones as they were asked.
    pub moves: Vec<Row>,
    pub pairs: Vec<(String, String)>,
}

impl Batch {
    /// The same batch done the other way: what was written is put back, and what moved returns,
    /// the last row first.
    pub fn inverse(&self) -> Self {
        let files = self.files.iter().rev().map(|held| Replace {
            path: held.path.clone(),
            before: held.after.clone(),
            after: held.before.clone(),
        });
        Self {
            files: files.collect(),
            moves: self.moves.iter().rev().map(Row::reversed).collect(),
            pairs: self
                .pairs
                .iter()
                .rev()
                .map(|(from, to)| (to.clone(), from.clone()))
                .collect(),
        }
    }
}

/// The step a batch is at, for a test to stop it between two rows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Before(usize),
    After(usize),
}

fn said(why: &str, name: &str) -> io::Error {
    io::Error::other([why, ": ", name].concat())
}

fn folder(state: &Path) -> PathBuf {
    state.join(FOLDER)
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    let held = fs::read(path)?;
    if held.len() > LIMIT {
        return Err(said(
            "a file is larger than it can be",
            &path.to_string_lossy(),
        ));
    }
    Ok(held)
}

fn written(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Put `bytes` at `path`, which must hold `expected` now. Staged beside it and renamed over it.
fn replaced(path: &Path, expected: &[u8], bytes: &[u8]) -> io::Result<()> {
    if read(path)? != expected {
        return Err(said("changed by someone else", &path.to_string_lossy()));
    }
    let staged = path.with_extension([&std::process::id().to_string(), ".frameworks.tmp"].concat());
    written(&staged, bytes)?;
    let done = fs::rename(&staged, path);
    if done.is_err() {
        let _ = fs::remove_file(&staged);
    }
    done?;
    if read(path)? != bytes {
        return Err(said(
            "the file does not hold what was written",
            &path.to_string_lossy(),
        ));
    }
    Ok(())
}

/// Give a file its new name without ever replacing a file at that name: the file gets the second
/// name first, and the first is removed once both are seen to be one file.
fn renamed(project: &Path, row: &Row) -> io::Result<()> {
    let (from, to) = (project.join(&row.from), project.join(&row.to));
    fs::hard_link(&from, &to)?;
    if read(&from)? != read(&to)? {
        let _ = fs::remove_file(&to);
        return Err(said("the file at its new name differs", &row.to));
    }
    fs::remove_file(&from)
}

fn plan_text(project: &Path, batch: &Batch) -> String {
    let mut text = String::from("frameworks-resource-intent 1\n");
    text.push_str(&["project ", &project.to_string_lossy(), "\n"].concat());
    for (index, held) in batch.files.iter().enumerate() {
        text.push_str(&["replace ", &index.to_string(), " ", &held.path, "\n"].concat());
    }
    for row in &batch.moves {
        let size = row.size.to_string();
        text.push_str(
            &[
                "move ",
                &size,
                " ",
                &row.sum.to_string(),
                " ",
                &row.from,
                " ",
                &row.to,
                "\n",
            ]
            .concat(),
        );
    }
    text
}

/// Write the plan and the bytes of both sides before anything is touched.
fn record(state: &Path, project: &Path, batch: &Batch) -> io::Result<PathBuf> {
    let root = folder(state);
    fs::create_dir_all(&root)?;
    let dir = root.join("batch");
    fs::create_dir(&dir).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            said(RECOVERY, "an earlier change of files is not settled")
        } else {
            error
        }
    })?;
    for (index, held) in batch.files.iter().enumerate() {
        written(
            &dir.join([&index.to_string(), ".before"].concat()),
            &held.before,
        )?;
        written(
            &dir.join([&index.to_string(), ".after"].concat()),
            &held.after,
        )?;
    }
    written(&dir.join(PLAN), plan_text(project, batch).as_bytes())?;
    written(&dir.join(STATE), PENDING.as_bytes())?;
    Ok(dir)
}

fn settle(dir: &Path) -> io::Result<()> {
    let state = dir.join(STATE);
    fs::remove_file(&state)?;
    written(&state, COMMITTED.as_bytes())?;
    fs::remove_dir_all(dir)
}

/// What is to be done with `batch` in `project` is done whole, or is put back and said.
pub fn apply(
    state: &Path,
    project: &Path,
    batch: &Batch,
    mut hook: impl FnMut(Step) -> io::Result<()>,
) -> Result<(), String> {
    if folder(state).join("batch").exists() {
        return Err([RECOVERY, ": an earlier change of files is not settled"].concat());
    }
    // The moves are looked at again: a file that appeared beside one, or names one, is not missed.
    if !batch.pairs.is_empty() {
        let mut now = builder::expand(
            project,
            &batch.pairs,
            &std::sync::atomic::AtomicBool::new(false),
        )?;
        let mut held = batch.moves.clone();
        now.sort_by(|a, b| a.from.cmp(&b.from));
        held.sort_by(|a, b| a.from.cmp(&b.from));
        if now != held {
            return Err(String::from(
                "The files changed since the plan. Run it again",
            ));
        }
    }
    for held in &batch.files {
        let path = project.join(&held.path);
        if read(&path).map_err(|error| error.to_string())? != held.before {
            return Err([
                &held.path,
                " changed since the tool looked at it. Run it again",
            ]
            .concat());
        }
    }
    for row in &batch.moves {
        builder::ready(project, row)?;
    }
    let dir = record(state, project, batch).map_err(|error| error.to_string())?;
    let rows = batch.files.len() + batch.moves.len();
    let mut done = 0;
    let mut failure = None;
    for index in 0..rows {
        let step = hook(Step::Before(index)).and_then(|()| match batch.files.get(index) {
            Some(held) => replaced(&project.join(&held.path), &held.before, &held.after),
            None => {
                let row = batch.moves.get(index - batch.files.len());
                row.map_or(Ok(()), |row| renamed(project, row))
            }
        });
        let step = step.and_then(|()| hook(Step::After(index)));
        match step {
            Ok(()) => done = index + 1,
            Err(error) => {
                // A row that was begun may be half done: it is looked at with the rest.
                done = index + 1;
                failure = Some(error.to_string());
                break;
            }
        }
    }
    let Some(why) = failure else {
        return settle(&dir).map_err(|error| error.to_string());
    };
    let left = put_back(project, batch, done, &dir);
    if left.is_empty() {
        let _ = fs::remove_dir_all(&dir);
        Err([&why, "\nAll completed changes were reversed."].concat())
    } else {
        Err([
            &why,
            "\n",
            RECOVERY,
            "; files preserved at:\n",
            &left.join("\n"),
        ]
        .concat())
    }
}

/// Put back the first `done` rows, last first, each only if it is as the batch left it. What
/// cannot be settled is listed.
fn put_back(project: &Path, batch: &Batch, done: usize, dir: &Path) -> Vec<String> {
    let mut left = Vec::new();
    for index in (0..done).rev() {
        match batch.files.get(index) {
            Some(held) => {
                let path = project.join(&held.path);
                match read(&path) {
                    Ok(now) if now == held.before => {}
                    Ok(now) if now == held.after => {
                        if replaced(&path, &held.after, &held.before).is_err() {
                            left.push(held.path.clone());
                        }
                    }
                    _ => left.push(held.path.clone()),
                }
            }
            None => {
                let Some(row) = batch.moves.get(index - batch.files.len()) else {
                    continue;
                };
                if let Err(why) = unmove(project, row) {
                    left.push([&row.to, " → ", &row.from, ": ", &why].concat());
                }
            }
        }
    }
    if !left.is_empty() {
        left.push(
            [
                "copies of the files before and after: ",
                &dir.to_string_lossy(),
            ]
            .concat(),
        );
    }
    left
}

/// A row done is undone only if the file at its new name is the one that moved. A row that was
/// begun leaves two names for one file, and the second is then removed.
fn unmove(project: &Path, row: &Row) -> Result<(), String> {
    let (from, to) = (project.join(&row.from), project.join(&row.to));
    let (first, second) = (from.exists(), to.exists());
    match (first, second) {
        (true, false) => Ok(()),
        (true, true) => {
            let same = read(&from).ok() == read(&to).ok();
            if same {
                fs::remove_file(&to).map_err(|error| error.to_string())
            } else {
                Err(String::from("both names hold different files"))
            }
        }
        (false, true) => {
            builder::ready(project, &row.reversed())?;
            renamed(project, &row.reversed()).map_err(|error| error.to_string())
        }
        (false, false) => Err(String::from("the file is gone")),
    }
}

/// An earlier batch that was interrupted: put back when it was not finished, dropped when it was.
/// What cannot be settled is returned, and the files and copies stay.
pub fn recover(state: &Path) -> Option<String> {
    let dir = folder(state).join("batch");
    let held = fs::read_to_string(dir.join(STATE)).ok();
    let Some(held) = held else {
        // Nothing written means nothing was begun.
        return fs::remove_dir_all(&dir)
            .err()
            .filter(|_| dir.exists())
            .map(|e| e.to_string());
    };
    if held.trim() == COMMITTED {
        return fs::remove_dir_all(&dir)
            .err()
            .map(|error| error.to_string());
    }
    let plan = fs::read_to_string(dir.join(PLAN)).ok()?;
    let mut lines = plan.lines();
    let (_, project) = lines.nth(1)?.split_once(' ')?;
    let project = Path::new(project);
    let mut batch = Batch {
        files: Vec::new(),
        moves: Vec::new(),
        pairs: Vec::new(),
    };
    for line in lines {
        let mut words = line.splitn(2, ' ');
        match (words.next(), words.next()) {
            (Some("replace"), Some(rest)) => {
                let (index, path) = rest.split_once(' ')?;
                let before = read(&dir.join([index, ".before"].concat())).ok()?;
                let after = read(&dir.join([index, ".after"].concat())).ok()?;
                batch.files.push(Replace {
                    path: path.to_owned(),
                    before,
                    after,
                });
            }
            (Some("move"), Some(rest)) => {
                let mut parts = rest.splitn(4, ' ');
                let size = parts.next()?.parse().ok()?;
                let sum = parts.next()?.parse().ok()?;
                batch.moves.push(Row {
                    from: parts.next()?.to_owned(),
                    to: parts.next()?.to_owned(),
                    size,
                    sum,
                });
            }
            _ => return Some(String::from("An unrecognized plan of file changes is kept")),
        }
    }
    let rows = batch.files.len() + batch.moves.len();
    let left = put_back(project, &batch, rows, &dir);
    if left.is_empty() {
        fs::remove_dir_all(&dir)
            .err()
            .map(|error| error.to_string())
    } else {
        Some([RECOVERY, "; files preserved at:\n", &left.join("\n")].concat())
    }
}

#[cfg(test)]
mod tests;
