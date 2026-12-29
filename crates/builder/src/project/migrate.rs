//! What a new library leaves without an answer in the scenes and resources of
//! a project, and how each of them would read with it.

mod mentions;

pub(super) use mentions::mentions;

use super::files::{place, project_files};
use super::scenes::{File, Scenes};
use super::text::{Entry, Section, Span, Text, quoted, unquoted};
use compiler::{Contract, Kept, Relied, Seen, Sort};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The largest script that is looked through.
const LARGEST: u64 = 4 << 20;

/// One place that names something that changed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Use {
    /// What the engine calls the file.
    pub file: String,
    /// The node or resource in it.
    pub place: String,
    /// What it says now.
    pub held: String,
    /// What it would say, or nothing when that is lost.
    pub proposed: Option<String>,
}

/// A file as it is and as it would be.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Edit {
    pub path: PathBuf,
    pub before: String,
    pub after: String,
}

/// What publishing a library would do to the files of its project.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Migration {
    pub uses: Vec<Use>,
    pub edits: Vec<Edit>,
    /// Places that only their author can change, and scripts that name
    /// something that changed.
    pub mentions: Vec<String>,
    /// Files nobody looked into.
    pub unread: Vec<String>,
}

impl Migration {
    /// Whether nothing of the project is in the way of the new library.
    pub fn is_empty(&self) -> bool {
        self.uses.is_empty() && self.edits.is_empty() && self.unread.is_empty()
    }

    /// Whether a file that may use what changed was not looked into. Nothing
    /// can then be said of it, so nothing is migrated.
    pub fn blocked(&self) -> bool {
        !self.unread.is_empty()
    }
}

/// A class of the library that is published and what becomes of it.
#[derive(Clone, Copy)]
struct Change<'c> {
    old: &'c Relied,
    new: Option<&'c Relied>,
}

enum Fate<'c> {
    Same,
    /// What it is called now and how its value is written.
    Turned(&'c str, Option<String>),
    Lost,
}

/// Whether something the published library offers is no longer as it was.
/// What is only added asks nothing of the files of the project.
fn incompatible(change: &Change<'_>) -> bool {
    let Some(new) = change.new else { return true };
    new.name != change.old.name
        || new.base != change.old.base
        || change.old.members.iter().any(|old| {
            let same = |held: &Seen| change.same(old, held);
            !new.members
                .iter()
                .any(|held| same(held) && held.sort == old.sort && held.name == old.name)
        })
}

/// `value`, kept as `from`, as one of `to`.
fn turned(value: &str, from: &Kept, to: &Kept) -> Option<String> {
    if from == to {
        return Some(String::from(value));
    }
    let text = || match from {
        Kept::Whole | Kept::Real | Kept::Flag => Some(String::from(value)),
        Kept::Text | Kept::Name => unquoted(value),
        Kept::Path => unquoted(super::text::called(value, "NodePath")?),
        Kept::Cases(_) | Kept::Other(_) => None,
    };
    match (from, to) {
        (Kept::Whole, Kept::Real) => {
            let _whole: i64 = value.parse().ok()?;
            Some([value, ".0"].concat())
        }
        (Kept::Real, Kept::Whole) => {
            let whole = value.parse::<f64>().ok()?.trunc();
            (whole.abs() < 9e18).then(|| (whole as i64).to_string())
        }
        (Kept::Cases(old), Kept::Cases(new)) => {
            let number: i64 = value.parse().ok()?;
            let (id, _) = old.iter().find(|(_, held)| *held == number)?;
            let (_, now) = new.iter().find(|(held, _)| held == id)?;
            Some(now.to_string())
        }
        (Kept::Cases(_), Kept::Whole) => Some(String::from(value)),
        (_, Kept::Text) => Some(quoted(&text()?)),
        (Kept::Text, Kept::Name) => Some(["&", &quoted(&text()?)].concat()),
        (Kept::Text | Kept::Name, Kept::Path) => {
            Some(["NodePath(", &quoted(&text()?), ")"].concat())
        }
        _ => None,
    }
}

impl<'c> Change<'c> {
    /// What becomes of `old` in `new`. A class that was deleted and declared
    /// again is, for the engine, still the class of that name.
    fn of(old: &'c Relied, (before, after): (&'c Contract, &'c Contract)) -> Self {
        let kept = after.classes.iter().find(|new| new.id == old.id);
        let again = || {
            let claimed = |new: &Relied| before.classes.iter().any(|held| held.id == new.id);
            let mut classes = after.classes.iter();
            classes.find(|new| new.name == old.name && !claimed(new))
        };
        Self {
            old,
            new: kept.or_else(again),
        }
    }

    /// Whether the member `new` is the one that was `old`: the same
    /// declaration, or by its name when the class was declared again.
    fn same(&self, old: &Seen, new: &Seen) -> bool {
        match self.new {
            Some(class) if class.id != self.old.id => new.name == old.name,
            _ => new.id == old.id,
        }
    }

    fn fate(&self, name: &str, value: Option<&str>, wanted: impl Fn(&Sort) -> bool) -> Fate<'c> {
        let held = |seen: &&Seen| seen.name == name && wanted(&seen.sort);
        let Some(old) = self.old.members.iter().find(held) else {
            return Fate::Same;
        };
        let alike = |seen: &&Seen| self.same(old, seen) && wanted(&seen.sort);
        let Some(new) = self.new.and_then(|class| class.members.iter().find(alike)) else {
            return Fate::Lost;
        };
        if new.name == old.name && new.sort == old.sort {
            return Fate::Same;
        }
        match (&old.sort, &new.sort, value) {
            (Sort::Property(from), Sort::Property(to), Some(value)) => {
                match turned(value, from, to) {
                    Some(now) if new.name == old.name && now == value => Fate::Same,
                    Some(now) => Fate::Turned(&new.name, Some(now)),
                    None => Fate::Lost,
                }
            }
            _ => Fate::Turned(&new.name, None),
        }
    }

    /// What a scene calls the class now. One that is gone leaves what it was
    /// made of.
    fn name(&self) -> &'c str {
        match self.new {
            Some(new) => &new.name,
            None => &self.old.base,
        }
    }
}

/// What is being changed in one file.
struct Work<'w> {
    file: &'w File,
    edits: Vec<(Span, String)>,
    uses: Vec<Use>,
}

impl Work<'_> {
    fn note(&mut self, place: &str, held: String, proposed: Option<String>) {
        self.uses.push(Use {
            file: self.file.place.clone(),
            place: String::from(place),
            held,
            proposed,
        });
    }

    fn text(&self) -> &Text {
        &self.file.text
    }

    /// The class named by the `type` of a header.
    fn header(&mut self, section: &Section, place: &str, changes: &[Change<'_>]) {
        let Some(entry) = self.text().attribute(section, "type") else {
            return;
        };
        let held = self.text().at(&entry.value);
        let named = |change: &&Change<'_>| unquoted(held).as_deref() == Some(&*change.old.name);
        let Some(change) = changes.iter().find(named) else {
            return;
        };
        let now = change.name();
        if now == change.old.name && change.new.is_some() {
            return;
        }
        self.edits.push((entry.value.clone(), quoted(now)));
        self.note(place, change.old.name.clone(), Some(String::from(now)));
    }

    /// The values kept for an instance of a class.
    fn values(&mut self, section: &Section, place: &str, change: &Change<'_>) {
        for entry in &section.entries {
            let key = self.text().at(&entry.key).trim_matches('"');
            let value = self.text().at(&entry.value);
            let held = [key, " = ", value].concat();
            match change.fate(key, Some(value), |sort| matches!(sort, Sort::Property(_))) {
                Fate::Same => {}
                Fate::Turned(name, now) => {
                    let now = match now {
                        Some(held) => held,
                        None => String::from(value),
                    };
                    let text = [name, " = ", &now].concat();
                    let span = entry.key.start..entry.value.end;
                    self.edits.push((span, text.clone()));
                    self.note(place, held, Some(text));
                }
                Fate::Lost => {
                    let span = self.text().whole(entry);
                    self.edits.push((span, String::new()));
                    self.note(place, held, None);
                }
            }
        }
    }

    /// A signal joined to a method in the scene.
    fn connection(&mut self, scenes: &Scenes, section: &Section, changes: &[Change<'_>]) {
        let of = |work: &Self, key: &str| -> Option<usize> {
            let path = work.text().named(section, key)?;
            let held = scenes.held(work.file, &path)?;
            changes
                .iter()
                .position(|change| change.old.name == held.class)
        };
        let ends = [("signal", of(self, "from")), ("method", of(self, "to"))];
        let mut lost = false;
        let mut turns: Vec<(Entry, String)> = Vec::new();
        for (key, change) in ends {
            let change = change.and_then(|at| changes.get(at));
            let Some((change, entry)) = change.zip(self.text().attribute(section, key)) else {
                continue;
            };
            let Some(name) = unquoted(self.text().at(&entry.value)) else {
                continue;
            };
            let wanted = |sort: &Sort| match key {
                "signal" => *sort == Sort::Signal,
                _ => *sort == Sort::Method,
            };
            match change.fate(&name, None, wanted) {
                Fate::Same => {}
                Fate::Turned(now, _) => turns.push((entry.clone(), String::from(now))),
                Fate::Lost => lost = true,
            }
        }
        if !lost && turns.is_empty() {
            return;
        }
        let read = |key: &str| {
            let found = self.text().named(section, key);
            found.into_iter().collect()
        };
        let mut names = [read("signal"), read("method")];
        let joined = |[signal, method]: &[String; 2]| [signal.as_str(), " → ", method].concat();
        let (place, held) = (read("from"), joined(&names));
        if lost {
            let end = section
                .attributes
                .last()
                .map_or(section.tag.end, |entry| entry.value.end);
            let start = section.tag.start.saturating_sub(1);
            let line = Entry {
                key: start..start,
                value: end..end,
            };
            self.edits.push((self.text().whole(&line), String::new()));
            self.note(&place, held, None);
            return;
        }
        for (entry, now) in turns {
            let at = usize::from(self.text().at(&entry.key) == "method");
            if let Some(name) = names.get_mut(at) {
                name.clone_from(&now);
            }
            self.edits.push((entry.value, quoted(&now)));
        }
        self.note(&place, held, Some(joined(&names)));
    }

    fn whole(&mut self, scenes: &Scenes, changes: &[Change<'_>]) {
        let file = self.file;
        let of = |class: Option<String>| {
            let class = class?;
            changes.iter().find(|change| change.old.name == class)
        };
        let mut nodes = file.nodes.iter().peekable();
        for (at, section) in file.text.sections.iter().enumerate() {
            let tag = file.text.tag(section);
            let class = || file.text.named(section, "type");
            match tag {
                "gd_resource" | "ext_resource" => self.header(section, tag, changes),
                "sub_resource" => {
                    let place = file.text.named(section, "id");
                    let place: String = place.into_iter().collect();
                    self.header(section, &place, changes);
                    if let Some(change) = of(class()) {
                        self.values(section, &place, change);
                    }
                }
                "resource" => {
                    if let Some(change) = of(file.class.clone()) {
                        self.values(section, tag, change);
                    }
                }
                "node" => {
                    let Some(node) = nodes.next_if(|node| node.section == at) else {
                        continue;
                    };
                    self.header(section, &node.path, changes);
                    let held = scenes.held(file, &node.path);
                    if let Some(change) = of(held.map(|held| held.class)) {
                        self.values(section, &node.path, change);
                    }
                }
                "connection" => self.connection(scenes, section, changes),
                _ => {}
            }
        }
    }
}

/// Every name that scenes and scripts could use and that is no longer there.
fn gone<'c>(changes: &[Change<'c>]) -> Vec<&'c str> {
    let mut names = Vec::new();
    for change in changes {
        if change.new.is_none_or(|new| new.name != change.old.name) {
            names.push(change.old.name.as_str());
        }
        let members = change.old.members.iter();
        let members = members.filter(|old| {
            let news = change.new.map_or(&[][..], |new| &new.members);
            // A property that keeps another kind of value is not the same.
            !news.iter().any(|new| {
                new.name == old.name
                    && (!matches!(old.sort, Sort::Property(_)) || new.sort == old.sort)
            })
        });
        names.extend(members.map(|old| old.name.as_str()));
    }
    names.sort_unstable();
    names.dedup();
    names
}

/// What publishing `new` in the place of `old` does to the project in `root`.
pub fn migration(
    root: &Path,
    (old, new): (&Contract, &Contract),
    cancel: &AtomicBool,
) -> io::Result<Migration> {
    let contracts = (old, new);
    let changes = old.classes.iter().map(|held| Change::of(held, contracts));
    let changes: Vec<Change<'_>> = changes.filter(incompatible).collect();
    let mut made = Migration::default();
    if changes.is_empty() {
        return Ok(made);
    }
    let scenes = Scenes::read(root, cancel)?;
    let names = gone(&changes);
    for file in &scenes.files {
        let mut work = Work {
            file,
            edits: Vec::new(),
            uses: Vec::new(),
        };
        work.whole(&scenes, &changes);
        let before = file.text.source.clone();
        let after = file.text.edited(work.edits);
        // A path to a property, as animations keep them, says which node it
        // is of and not of which class.
        for line in after.lines().filter(|line| line.contains("NodePath(")) {
            let path = |name: &&&str| {
                let wanted = [":", name].concat();
                line.split(&wanted)
                    .skip(1)
                    .any(|rest| rest.starts_with(['"', ':']))
            };
            if let Some(name) = names.iter().find(path) {
                made.mentions
                    .push([&file.place, ": a path to ", name].concat());
            }
        }
        made.uses.extend(work.uses);
        if after != before {
            made.edits.push(Edit {
                path: file.path.clone(),
                before,
                after,
            });
        }
    }
    for path in project_files(root, &["gd", "cs"], cancel)? {
        let name = place(root, &path);
        match crate::paths::read(&path, LARGEST).map(|held| held.map(String::from_utf8)) {
            Ok(Some(Ok(text))) => mentions(&name, &text, &names, &mut made.mentions),
            // One that went while the project was read says nothing either.
            Ok(None) | Ok(Some(Err(_))) | Err(_) => made.unread.push(name),
        }
    }
    made.unread.extend(scenes.binary);
    let broken = scenes.broken.into_iter();
    made.unread
        .extend(broken.map(|(file, why)| [&file, ": ", &why].concat()));
    for held in [&mut made.mentions, &mut made.unread] {
        held.sort();
        held.dedup();
    }
    Ok(made)
}
