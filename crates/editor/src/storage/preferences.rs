//! Personal preferences, kept in the user's state folder and never in
//! documents: how the interface looks, and where the engine and the user's
//! own project are.

use super::{Base, Disk, Expect, Fs as _, Published, StoreError, disk, publish_state};
use crate::theme::Contrast;
use std::path::{Path, PathBuf};
use std::time::Duration;
use visual::document::{GraphId, valid_graph_name};
use visual::graph::Position;
use visual::semantic::{MAX_MARKS, Mark};

#[cfg(test)]
mod tests;

const HEAD: &str = "frameworks-preferences 1";
const MAX_BYTES: usize = 256 * 1024;
/// More than these is a list to search, not a list of favorites.
const MAX_FAVORITES: usize = 32;

/// An entry of the palette the user keeps at hand.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Favorite {
    /// The class of the engine it is of; empty for a node of the language.
    pub owner: String,
    pub label: String,
}

impl Favorite {
    pub fn new(owner: &str, label: &str) -> Self {
        Self {
            owner: owner.into(),
            label: label.into(),
        }
    }
}

/// How long what execution has just passed through stays brighter than the
/// rest of the run.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Fade {
    Off,
    Brief,
    #[default]
    Normal,
    Long,
}

impl Fade {
    pub const ALL: [Self; 4] = [Self::Off, Self::Brief, Self::Normal, Self::Long];

    pub const fn duration(self) -> Duration {
        Duration::from_secs(match self {
            Self::Off => 0,
            Self::Brief => 1,
            Self::Normal => 3,
            Self::Long => 10,
        })
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Brief => "1 s",
            Self::Normal => "3 s",
            Self::Long => "10 s",
        }
    }
}

/// What the user chose. Every field is optional by nature: what was never
/// chosen is the approved default, which for the engine and the project is
/// whatever the environment says.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Preferences {
    pub contrast: Contrast,
    /// Whether a compilation that fails leads to its first error at once.
    pub jump_to_errors: bool,
    pub fade: Fade,
    /// The Godot executable the game is built against and run with.
    pub engine: Option<PathBuf>,
    /// The engine project Run starts; none runs the editor's own sandbox.
    pub project: Option<PathBuf>,
    /// Whether a start opens the project of the last session by itself.
    pub reopen_last_project: bool,
    /// Where the projects that may run are, the last allowed at the end.
    pub trusted: Vec<PathBuf>,
    /// The bookmarks of this person, each with the document it is in.
    pub marks: Vec<(u128, Mark)>,
    /// The entries of the palette that are listed first.
    pub favorites: Vec<Favorite>,
}

impl Preferences {
    /// Keep `entry` at hand, or stop doing so.
    pub fn favor(&mut self, entry: Favorite) {
        match self.favorites.iter().position(|held| *held == entry) {
            Some(at) => {
                self.favorites.remove(at);
            }
            None if self.favorites.len() < MAX_FAVORITES => self.favorites.push(entry),
            None => {}
        }
    }
}

/// Where they are kept, when there is a state folder.
pub fn file() -> Option<PathBuf> {
    let drafts = super::draft::directory()?;
    Some(drafts.parent()?.join("preferences.txt"))
}

/// Why a file that is there was not taken, which also forbids replacing it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unread {
    /// Its first line is not the one this version writes.
    Version,
    Failed(StoreError),
}

impl Unread {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Version => {
                "The preferences file is of another version · it is kept until preferences are reloaded"
            }
            Self::Failed(StoreError::Busy) => {
                "Another program is using the preferences file · reload preferences to save them"
            }
            Self::Failed(_) => {
                "The preferences file could not be read · reload preferences to save them"
            }
        }
    }
}

/// The stored choices and what a write must still find there. No file is the
/// defaults, to be created.
pub fn load(file: &Path) -> Result<(Preferences, Expect), Unread> {
    match Disk.read(file, MAX_BYTES) {
        Ok(bytes) => Ok((parse(&bytes)?, Expect::Matches(Base::of(&bytes)))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok((Preferences::default(), Expect::Absent))
        }
        Err(error) => Err(Unread::Failed(disk::classify(&error))),
    }
}

/// The stored choices, for who only reads them: the default when there are
/// none to take.
pub fn read(file: &Path) -> Preferences {
    match load(file) {
        Ok((held, _)) => held,
        Err(_) => Preferences::default(),
    }
}

/// A line that is not understood is left out rather than trusted.
fn parse(bytes: &[u8]) -> Result<Preferences, Unread> {
    if bytes.len() > MAX_BYTES {
        return Err(Unread::Failed(StoreError::TooLarge));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Unread::Failed(StoreError::NotText))?;
    let mut lines = text.lines();
    if lines.next() != Some(HEAD) {
        return Err(Unread::Version);
    }
    let mut held = Preferences::default();
    for line in lines {
        match line.split_once(' ') {
            Some(("contrast", "high")) => held.contrast = Contrast::High,
            Some(("jump-to-errors", "on")) => held.jump_to_errors = true,
            Some(("reopen-last-project", "on")) => held.reopen_last_project = true,
            Some(("trace-fade", word)) => {
                let mut known = Fade::ALL.into_iter();
                if let Some(fade) = known.find(|fade| fade.label() == word) {
                    held.fade = fade;
                }
            }
            Some(("engine", path)) if !path.is_empty() => held.engine = Some(PathBuf::from(path)),
            Some(("project", path)) if !path.is_empty() => {
                held.project = Some(PathBuf::from(path));
            }
            Some(("trusted", path)) if !path.is_empty() => held.trusted.push(PathBuf::from(path)),
            Some(("bookmark", rest)) if held.marks.len() < MAX_MARKS => {
                held.marks.extend(mark(rest));
            }
            Some(("favorite", rest)) if held.favorites.len() < MAX_FAVORITES => {
                if let Some((owner, label)) = rest.split_once('\t') {
                    held.favorites.push(Favorite::new(owner, label));
                }
            }
            _ => {}
        }
    }
    Ok(held)
}

const HERE: &str = "-";

fn mark(line: &str) -> Option<(u128, Mark)> {
    let mut words = line.splitn(6, ' ');
    let document = u128::from_str_radix(words.next()?, 16).ok()?;
    let graph = GraphId::new(words.next()?.parse().ok()?);
    let at = Position::new(words.next()?.parse().ok()?, words.next()?.parse().ok()?);
    let node = match words.next()? {
        HERE => None,
        node => Some(node.parse().ok()?),
    };
    let name = words.next().filter(|name| valid_graph_name(name))?.into();
    let mark = Mark {
        name,
        graph,
        node,
        at,
    };
    Some((document, mark))
}

fn hex(mut number: u128) -> String {
    let mut digits = Vec::new();
    while digits.is_empty() || number > 0 {
        digits.extend(char::from_digit((number % 16) as u32, 16));
        number /= 16;
    }
    digits.into_iter().rev().collect()
}

/// The one line a path is stored as, or why it cannot be.
fn stored(path: &Path) -> Result<&str, StoreError> {
    match path.to_str() {
        Some(text) if !text.contains(['\n', '\r']) => Ok(text),
        _ => Err(StoreError::InvalidPath),
    }
}

/// Publish the choices over what `expect` says is there.
pub fn write(
    file: &Path,
    preferences: &Preferences,
    expect: Expect,
) -> Result<Published, StoreError> {
    publish_state(file, serialize(preferences)?.as_bytes(), expect)
}

fn serialize(preferences: &Preferences) -> Result<String, StoreError> {
    let mut text = [HEAD, "\ncontrast "].concat();
    text.push_str(match preferences.contrast {
        Contrast::Standard => "standard",
        Contrast::High => "high",
    });
    text.push('\n');
    if preferences.jump_to_errors {
        text.push_str("jump-to-errors on\n");
    }
    if preferences.reopen_last_project {
        text.push_str("reopen-last-project on\n");
    }
    if preferences.fade != Fade::default() {
        text.push_str("trace-fade ");
        text.push_str(preferences.fade.label());
        text.push('\n');
    }
    let chosen = [
        ("engine ", &preferences.engine),
        ("project ", &preferences.project),
    ];
    let chosen = chosen
        .into_iter()
        .filter_map(|(name, path)| Some((name, path.as_ref()?)));
    let trusted = preferences.trusted.iter().map(|path| ("trusted ", path));
    for (name, path) in chosen.chain(trusted) {
        text.push_str(name);
        text.push_str(stored(path)?);
        text.push('\n');
    }
    for (document, mark) in &preferences.marks {
        let node = mark.node.map(|node| node.to_string());
        let words = [
            hex(*document),
            mark.graph.number().to_string(),
            mark.at.x().to_string(),
            mark.at.y().to_string(),
            node.map_or_else(|| String::from(HERE), String::from),
        ];
        text.push_str("bookmark ");
        text.push_str(&words.join(" "));
        text.push(' ');
        text.extend(mark.name.chars().map(|held| match held {
            '\n' | '\r' => ' ',
            other => other,
        }));
        text.push('\n');
    }
    for favorite in &preferences.favorites {
        let words = [favorite.owner.as_str(), &favorite.label];
        if words.iter().any(|word| word.contains(['\t', '\n', '\r'])) {
            continue;
        }
        text.push_str("favorite ");
        text.push_str(&words.join("\t"));
        text.push('\n');
    }
    // What could not be read back is not written.
    if text.len() > MAX_BYTES {
        return Err(StoreError::TooLarge);
    }
    Ok(text)
}
