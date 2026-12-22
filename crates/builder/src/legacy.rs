//! What a project holds that Frameworks does not run: scripts, in files or inside scenes, and the
//! plugins of the Godot editor it enables. Frameworks starts the engine on a project only after
//! looking for these, so that nothing of the kind runs on its account. Data, shaders and native
//! extensions are not found here; the files stay where they are, for their author to correct.

mod inspect;
mod migrate;

use crate::paths;
use crate::project::project_files;
use inspect::Kind;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub use migrate::{Legacy, find, remove};

const SETTINGS: &str = "project.godot";
/// The most of one text that is read to inspect it.
const LARGEST: u64 = 16 << 20;
/// The most that is told to the author at once.
const SHOWN: usize = 8;

/// One thing found, where it is and what it is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Leftover {
    pub path: String,
    /// From one; zero for the whole file.
    pub line: usize,
    /// What the file refers to there, when something.
    pub names: String,
    pub why: &'static str,
}

fn named(root: &Path, path: &Path) -> String {
    let inside = match path.strip_prefix(root) {
        Ok(inside) => inside,
        Err(_) => path,
    };
    let spelled = inside.to_string_lossy().replace('\\', "/");
    ["res://", &spelled].concat()
}

/// The text of the file at `path`, or why it cannot be inspected.
fn source(path: &Path) -> Result<String, &'static str> {
    let file = fs::File::open(path).map_err(|_| inspect::UNREAD)?;
    let mut held = String::new();
    let read = file.take(LARGEST + 1).read_to_string(&mut held);
    if read.is_err() {
        return Err(inspect::UNREAD);
    }
    if held.len() as u64 > LARGEST {
        return Err(inspect::LARGE);
    }
    Ok(held)
}

/// The files of one project as they are inspected, each once.
struct Scan<'r> {
    root: &'r Path,
    found: Vec<Leftover>,
    queue: Vec<PathBuf>,
}

impl Scan<'_> {
    fn tell(&mut self, path: String, line: usize, names: String, why: &'static str) {
        self.found.push(Leftover {
            path,
            line,
            names,
            why,
        });
    }

    /// Keep what one text said, and give the files it refers to that are inspected too: also
    /// those in a folder the engine does not list, which it still loads by path.
    fn take(&mut self, place: &str, read: inspect::Read) -> Vec<PathBuf> {
        for said in read.said {
            if said.why == inspect::PLUGIN {
                self.tell(said.names, 0, String::new(), said.why);
            } else {
                self.tell(place.to_owned(), said.line, said.names, said.why);
            }
        }
        let mut refers = Vec::new();
        for name in read.refers {
            let Some(inside) = name.strip_prefix("res://") else {
                continue;
            };
            let kind = inspect::kind(inside);
            if inside.starts_with(".godot/") || !matches!(kind, Kind::Binary | Kind::Data) {
                continue;
            }
            if paths::plain(Path::new(inside)).is_err() {
                self.tell(place.to_owned(), 0, name, inspect::UNREAD);
                continue;
            }
            let path = self.root.join(inside);
            if path.is_file() {
                refers.push(path);
            }
        }
        refers
    }

    fn file(&mut self, path: &Path) {
        let place = named(self.root, path);
        match inspect::kind(&place) {
            Kind::Program => self.tell(place, 0, String::new(), inspect::SCRIPT),
            Kind::Binary => self.tell(place, 0, String::new(), inspect::OPAQUE),
            Kind::Data => match source(path) {
                Ok(text) => {
                    let refers = self.take(&place, inspect::data(text));
                    self.queue.extend(refers);
                }
                Err(why) => self.tell(place, 0, String::new(), why),
            },
            Kind::Other => {}
        }
    }
}

/// Whether the file `name` is, by its name, a script of the engine's languages.
pub(crate) fn is_program(name: &str) -> bool {
    inspect::kind(name) == Kind::Program
}

/// Everything in the project at `root` that Frameworks does not run, or cannot tell that it does
/// not. Nothing of the project runs to answer.
pub fn scan(root: &Path, cancel: &AtomicBool) -> io::Result<Vec<Leftover>> {
    let mut scan = Scan {
        root,
        found: Vec::new(),
        queue: Vec::new(),
    };
    let mut loaded = Vec::new();
    let settings = root.join(SETTINGS);
    if settings.try_exists()? {
        let place = named(root, &settings);
        match source(&settings) {
            Ok(text) => loaded = scan.take(&place, inspect::settings(text)),
            Err(why) => scan.tell(place, 0, String::new(), why),
        }
    }
    scan.queue = project_files(root, &inspect::looked_at(), cancel)?;
    scan.queue.extend(loaded);
    let mut seen = BTreeSet::new();
    let mut at = 0;
    while let Some(path) = scan.queue.get(at).cloned() {
        at += 1;
        if cancel.load(Ordering::Acquire) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        if seen.insert(named(root, &path).to_lowercase()) {
            scan.file(&path);
        }
    }
    Ok(scan.found)
}

/// Why the engine is not started on the project at `root`, or nothing when it may be.
pub fn admit(root: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let found = scan(root, cancel).map_err(|error| error.to_string())?;
    if found.is_empty() {
        return Ok(());
    }
    let mut said = String::from(
        "The project holds code that Frameworks does not run, or files it cannot verify. Correct them: ",
    );
    for finding in found.iter().take(SHOWN) {
        said.push_str("\n  ");
        said.push_str(&finding.path);
        if finding.line > 0 {
            said.push_str(&[":", &finding.line.to_string()].concat());
        }
        said.push_str(&[": ", finding.why].concat());
        if !finding.names.is_empty() {
            said.push_str(&[" (", &finding.names, ")"].concat());
        }
    }
    if found.len() > SHOWN {
        said.push_str(&["\n  and ", &(found.len() - SHOWN).to_string(), " more"].concat());
    }
    Err(said)
}

#[cfg(test)]
mod tests;
