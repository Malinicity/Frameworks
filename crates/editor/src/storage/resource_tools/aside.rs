//! Setting aside, whole, a folder of an earlier version that holds what Frameworks did not write.
//! Nothing tells whose each file is, so the author is shown all of them and all of them leave for
//! a copy outside the project, under the same record as any other change of its files.

use super::record::{self, FileRow, Intent, LIMIT};
use super::{Guard, rows};
use crate::storage::Base;
use builder::Legacy;
use std::fs;
use std::path::Path;

/// The folders an earlier version made.
const FOLDERS: [&str; 2] = ["addons/frameworks_bridge", "frameworks_tools"];
/// The most one folder can hold, so that one record can keep it.
const FILES: usize = 8192;
const TOTAL: u64 = 1 << 30;

/// A folder that cannot be recognised, with everything in it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Aside {
    pub folder: &'static str,
    /// Every file in it, its path under the project and what it holds.
    pub files: Vec<(String, Base)>,
    /// The folder and those inside it, the deepest first.
    folders: Vec<String>,
}

fn refused(folder: &str, why: &str, name: &str) -> String {
    [
        folder,
        " cannot be set aside: ",
        why,
        " ",
        name,
        ". Move it out by hand",
    ]
    .concat()
}

/// Everything in `folder`. A link is refused, never followed.
fn inventory(project: &Path, folder: &'static str) -> Result<Aside, String> {
    let said = |error: std::io::Error| refused(folder, &error.to_string(), "");
    let plain = |place: &str| {
        let held = fs::symlink_metadata(project.join(place)).map_err(said)?;
        let link = refused(folder, "a link or not a folder:", place);
        held.is_dir().then_some(()).ok_or(link)
    };
    if let Some(above) = Path::new(folder).parent().and_then(Path::to_str)
        && !above.is_empty()
    {
        plain(above)?;
    }
    let (mut files, mut folders, mut total) = (Vec::new(), Vec::new(), 0_u64);
    let mut walk = vec![String::from(folder)];
    while let Some(place) = walk.pop() {
        plain(&place)?;
        for entry in fs::read_dir(project.join(&place)).map_err(said)? {
            let entry = entry.map_err(said)?;
            let name = entry.file_name().into_string();
            let name = name.map_err(|_| refused(folder, "a name cannot be read in", &place))?;
            let inside = [&place, "/", &name].concat();
            let kind = entry.file_type().map_err(said)?;
            if kind.is_dir() {
                walk.push(inside);
            } else if kind.is_file() {
                let path = builder::contained(project, &inside).map_err(said)?;
                let bytes = record::bounded(&path, LIMIT).map_err(said)?;
                total += bytes.len() as u64;
                files.push((inside, Base::of(&bytes)));
            } else {
                return Err(refused(folder, "it holds a link:", &inside));
            }
            if files.len() > FILES || total > TOTAL {
                return Err(refused(folder, "it holds too much", ""));
            }
        }
        folders.push(place);
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    folders.sort_unstable();
    folders.reverse();
    Ok(Aside {
        folder,
        files,
        folders,
    })
}

/// The folders of `found` that cannot be recognised, and why one of them cannot even be listed.
pub fn unrecognised(project: &Path, found: &Legacy) -> (Vec<Aside>, Vec<String>) {
    let (mut listed, mut refusals) = (Vec::new(), Vec::new());
    for folder in FOLDERS {
        let other = found.others.iter().any(|held| {
            let rest = held.strip_prefix(folder);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        });
        if other {
            match inventory(project, folder) {
                Ok(held) => listed.push(held),
                Err(why) => refusals.push(why),
            }
        }
    }
    (listed, refusals)
}

/// The record of taking every file of `shown` away.
fn taking(project: &Path, shown: &Aside) -> Result<Intent, String> {
    let mut files = Vec::new();
    for (path, content) in &shown.files {
        let place = builder::contained(project, path).map_err(|error| error.to_string())?;
        let before = record::bounded(&place, LIMIT).map_err(|error| error.to_string())?;
        if Base::of(&before) != *content {
            return Err([path, " changed while it was read"].concat());
        }
        files.push(FileRow {
            path: path.clone(),
            before,
            after: None,
            identity: None,
        });
    }
    Ok(Intent {
        files,
        moves: Vec::new(),
    })
}

/// A new copy of the folder at `backup`, synced before anything leaves the project.
fn keep(backup: &Path, folders: &[String], intent: &Intent) -> std::io::Result<()> {
    if let Some(above) = backup.parent() {
        fs::create_dir_all(above)?;
    }
    fs::create_dir(backup)?;
    for folder in folders {
        fs::create_dir_all(backup.join(folder))?;
    }
    for held in &intent.files {
        record::written(&backup.join(&held.path), &held.before)?;
    }
    Ok(())
}

/// Each file that still holds what was copied, and then the folders, which must be empty.
fn take(project: &Path, folders: &[String], intent: &Intent) -> std::io::Result<()> {
    for held in &intent.files {
        rows::removed(&builder::contained(project, &held.path)?, &held.before)?;
    }
    for folder in folders {
        fs::remove_dir(project.join(folder))?;
    }
    Ok(())
}

/// Move the folder `shown` out of `project` into `backup`. Refused when it no longer holds exactly
/// what was shown; what fails leaves it where it was.
pub fn set_aside(
    state: &Path,
    project: &Path,
    backup: &Path,
    shown: &Aside,
) -> Result<Vec<String>, String> {
    let guard = Guard::writing(state, project)?;
    if inventory(project, shown.folder)? != *shown {
        return Err(String::from(
            "What the folder holds changed since it was shown. Look at it again",
        ));
    }
    if backup.starts_with(project) {
        return Err(String::from("The copy must be kept outside the project"));
    }
    let intent = taking(project, shown)?;
    keep(backup, &shown.folders, &intent).map_err(|error| error.to_string())?;
    let dir = guard.publish(&intent).map_err(|error| error.to_string())?;
    let done = take(project, &shown.folders, &intent).and_then(|()| record::commit(&dir));
    if let Err(why) = done {
        // Empty folders are not in the record.
        for folder in &shown.folders {
            drop(fs::create_dir_all(project.join(folder)));
        }
        let left = rows::put_back(project, &intent, intent.files.len());
        return Err(guard.reversed(&dir, why.to_string(), left));
    }
    // A cleanup that fails is tried again at the next admission.
    drop(guard.discard(&dir));
    let kept = backup.to_string_lossy();
    Ok(vec![[shown.folder, " was moved to ", &kept].concat()])
}
