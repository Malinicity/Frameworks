//! What a project holds that Frameworks does not run: scripts, in files or inside scenes, and the
//! plugins of the Godot editor it enables. Frameworks starts the engine on a project only after
//! looking for these, so that nothing of the kind runs on its account. Data, shaders and native
//! extensions are not found here; the files stay where they are, for their author to correct.

mod inspect;
mod migrate;

use crate::paths;
use crate::project::{LARGEST_SCENE, project_files};
use inspect::Kind;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub use migrate::{Legacy, find, remove};

const SETTINGS: &str = "project.godot";
/// Where the engine keeps which file each `uid://` names: the second when the
/// project asks for its folder without the dot.
const IDENTITIES: [&str; 2] = [".godot/uid_cache.bin", "godot/uid_cache.bin"];
/// The most of the settings and of a cache of identities that is read to inspect them.
const LARGEST: u64 = 256 << 20;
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

/// The bytes of the file at `path`, at most `most` of them, or why it cannot be inspected.
fn bytes(path: &Path, most: u64) -> Result<Vec<u8>, &'static str> {
    let file = fs::File::open(path).map_err(|_| inspect::UNREAD)?;
    let mut held = Vec::new();
    let read = file.take(most + 1).read_to_end(&mut held);
    if read.is_err() {
        return Err(inspect::UNREAD);
    }
    if held.len() as u64 > most {
        return Err(inspect::LARGE);
    }
    Ok(held)
}

/// The text of the file at `path`, at most `most` bytes of it, or why it cannot be inspected.
fn source(path: &Path, most: u64) -> Result<String, &'static str> {
    String::from_utf8(bytes(path, most)?).map_err(|_| inspect::UNREAD)
}

/// The next `N` bytes of `rest`.
fn next<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (held, after) = rest.split_first_chunk::<N>()?;
    *rest = after;
    Some(*held)
}

/// The paths a cache of identities names, or nothing when it is not whole. It
/// holds a count, then for each entry its number, the length of its path and
/// the path.
fn identified(mut rest: &[u8]) -> Option<Vec<&str>> {
    let count = u32::from_le_bytes(next(&mut rest)?);
    let mut paths = Vec::new();
    for _ in 0..count {
        let _number: [u8; 8] = next(&mut rest)?;
        let length = usize::try_from(u32::from_le_bytes(next(&mut rest)?)).ok()?;
        let (path, after) = rest.split_at_checked(length)?;
        paths.push(std::str::from_utf8(path).ok()?);
        rest = after;
    }
    Some(paths)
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
    /// those in a folder the engine does not list, its own `.godot` among them, which it still
    /// loads by path. What it makes there is looked at only when a text of the project names it,
    /// which the engine never writes.
    fn take(&mut self, place: &str, read: inspect::Read) -> Vec<PathBuf> {
        for said in read.said {
            if said.why == inspect::PLUGIN {
                self.tell(said.names, 0, String::new(), said.why);
            } else {
                self.tell(place.to_owned(), said.line, said.names, said.why);
            }
        }
        let refers = read.refers.iter();
        refers
            .filter_map(|name| self.followed(place, name))
            .collect()
    }

    /// The file that `name`, referred to from `place`, leads to, when it is one
    /// that is inspected.
    fn followed(&mut self, place: &str, name: &str) -> Option<PathBuf> {
        let inside = name.strip_prefix("res://")?;
        if inspect::kind(inside) == Kind::Other {
            return None;
        }
        if paths::plain(Path::new(inside)).is_err() {
            self.tell(place.to_owned(), 0, name.to_owned(), inspect::UNREAD);
            return None;
        }
        let path = self.root.join(inside);
        path.is_file().then_some(path)
    }

    /// Every file a cache of identities names, to be inspected: the engine loads
    /// by identity before it looks at a path, wherever the cache leads.
    fn identities(&mut self, path: &Path) -> Vec<PathBuf> {
        let place = named(self.root, path);
        let held = bytes(path, LARGEST);
        let names = held.as_deref().map_err(|why| *why);
        match names.and_then(|held| identified(held).ok_or(inspect::UNREAD)) {
            Ok(names) => names
                .into_iter()
                .filter_map(|name| self.followed(&place, name))
                .collect(),
            Err(why) => {
                self.tell(place, 0, String::new(), why);
                Vec::new()
            }
        }
    }

    fn file(&mut self, path: &Path) {
        let place = named(self.root, path);
        match inspect::kind(&place) {
            Kind::Program => self.tell(place, 0, String::new(), inspect::SCRIPT),
            Kind::Binary => self.tell(place, 0, String::new(), inspect::OPAQUE),
            Kind::Data => match source(path, LARGEST_SCENE) {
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
        match source(&settings, LARGEST) {
            Ok(text) => loaded = scan.take(&place, inspect::settings(text)),
            Err(why) => scan.tell(place, 0, String::new(), why),
        }
    }
    scan.queue = project_files(root, &inspect::looked_at(), cancel)?;
    scan.queue.extend(loaded);
    for held in IDENTITIES {
        let path = root.join(held);
        if path.try_exists()? {
            let identified = scan.identities(&path);
            scan.queue.extend(identified);
        }
    }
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
