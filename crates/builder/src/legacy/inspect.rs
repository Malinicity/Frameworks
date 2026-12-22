//! What one text of a project says of code of the engine's own languages. It is read as the data
//! Godot keeps it in: a comment or a text that only looks like a reference says nothing.

use crate::project::{Section, Span, Text, called, unquoted};

/// Files of code of the engine's own languages.
const PROGRAMS: [&str; 3] = ["gd", "gdc", "cs"];
/// Files whose text cannot be read, so that what they hold cannot be told.
const BINARY: [&str; 2] = ["scn", "res"];
/// Scenes and resources kept as text.
const DATA: [&str; 2] = ["tscn", "tres"];
/// The resource types that are a script.
const LANGUAGES: [&str; 3] = ["Script", "GDScript", "CSharpScript"];

pub(super) const SCRIPT: &str = "a script, which Frameworks does not run";
pub(super) const REFERS: &str = "refers to a script, which Frameworks does not run";
pub(super) const PLUGIN: &str = "an enabled plugin of the Godot editor";
pub(super) const EMBEDDED: &str = "a script kept inside the file";
pub(super) const UNREAD: &str = "cannot be read, so what it runs is not known";
pub(super) const LARGE: &str = "too large to be inspected";
pub(super) const OPAQUE: &str =
    "Binary resource could not be verified; save it as text (.tscn or .tres)";

/// What a file is for the inspection, by its name alone.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Program,
    Binary,
    Data,
    Other,
}

pub(super) fn kind(name: &str) -> Kind {
    let file = name.rsplit(['/', '\\']).next().map_or(name, |held| held);
    let Some((_, extension)) = file.rsplit_once('.') else {
        return Kind::Other;
    };
    let among = |known: &[&str]| {
        known
            .iter()
            .any(|held| extension.eq_ignore_ascii_case(held))
    };
    if among(&PROGRAMS) {
        Kind::Program
    } else if among(&BINARY) {
        Kind::Binary
    } else if among(&DATA) {
        Kind::Data
    } else {
        Kind::Other
    }
}

/// The extensions of every file the inspection looks at.
pub(super) fn looked_at() -> Vec<&'static str> {
    [&PROGRAMS[..], &BINARY[..], &DATA[..]].concat()
}

/// One thing a text says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Said {
    /// From one; zero for the whole file.
    pub line: usize,
    /// What is referred to, when something is.
    pub names: String,
    pub why: &'static str,
}

/// What a text says that is not admitted, and every other file of the project it refers to.
#[derive(Debug, Default)]
pub(super) struct Read {
    pub said: Vec<Said>,
    pub refers: Vec<String>,
}

impl Read {
    fn tell(&mut self, line: usize, names: String, why: &'static str) {
        self.said.push(Said { line, names, why });
    }

    fn unread(line: usize) -> Self {
        let mut read = Self::default();
        read.tell(line, String::new(), UNREAD);
        read
    }

    /// A reference to `path`, on the line of `at`.
    fn refer(&mut self, text: &Text, at: &Span, path: &str) {
        if kind(path) == Kind::Program {
            self.tell(text.line(at), path.to_owned(), REFERS);
        } else if path.starts_with("res://") {
            self.refers.push(path.to_owned());
        }
    }
}

fn plugins(text: &Text, section: &Section, read: &mut Read) {
    for entry in &section.entries {
        if text.at(&entry.key) != "enabled" {
            continue;
        }
        let value = text.at(&entry.value);
        let listed =
            called(value, "PackedStringArray").or_else(|| called(value, "PoolStringArray"));
        let names = listed.map(|listed| {
            let items = listed
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty());
            items.map(unquoted).collect::<Option<Vec<_>>>()
        });
        match names.flatten() {
            Some(names) => {
                for name in names {
                    read.tell(0, name, PLUGIN);
                }
            }
            None => read.tell(text.line(&entry.value), String::new(), UNREAD),
        }
    }
}

/// The settings of a project: the plugins they enable and what they load.
pub(super) fn settings(source: String) -> Read {
    let text = match Text::read(source) {
        Ok(text) => text,
        Err(broken) => return Read::unread(broken.0),
    };
    let mut read = Read::default();
    for section in &text.sections {
        let tag = text.tag(section);
        if tag == "editor_plugins" {
            plugins(&text, section, &mut read);
            continue;
        }
        for entry in &section.entries {
            let Some(value) = unquoted(text.at(&entry.value)) else {
                continue;
            };
            let path = value.strip_prefix('*').map_or(&*value, |held| held);
            if tag == "autoload" || path.starts_with("res://") {
                read.refer(&text, &entry.value, path);
            }
        }
    }
    read
}

/// A scene or resource kept as text: the scripts it holds or refers to.
pub(super) fn data(source: String) -> Read {
    let text = match Text::read(source) {
        Ok(text) => text,
        Err(broken) => return Read::unread(broken.0),
    };
    let headed = text.sections.get(1);
    let headed = headed.is_some_and(|held| matches!(text.tag(held), "gd_scene" | "gd_resource"));
    if !headed || text.sections.first().is_some_and(|s| !s.entries.is_empty()) {
        return Read::unread(1);
    }
    let mut read = Read::default();
    for section in &text.sections {
        let tag = text.tag(section);
        if matches!(tag, "gd_resource" | "ext_resource" | "sub_resource") {
            let language = text.named(section, "type");
            let language = language.is_some_and(|held| LANGUAGES.contains(&held.as_str()));
            let path = (tag == "ext_resource")
                .then(|| text.named(section, "path"))
                .flatten();
            match path {
                // A script, or any resource kept in a file of code.
                Some(path) if language || kind(&path) == Kind::Program => {
                    read.tell(text.line(&section.tag), path, REFERS);
                }
                Some(path) => read.refer(&text, &section.tag, &path),
                None if language => {
                    read.tell(text.line(&section.tag), String::new(), EMBEDDED);
                }
                None => {}
            }
        }
        for entry in &section.entries {
            if text.at(&entry.key) == "script/source" {
                read.tell(text.line(&entry.key), String::new(), EMBEDDED);
            }
        }
    }
    read
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_told_by_its_name_whatever_the_case() {
        for (name, expected) in [
            ("x/a.GD", Kind::Program),
            ("res://a.gdc", Kind::Program),
            ("A.Cs", Kind::Program),
            ("b.SCN", Kind::Binary),
            ("b.res", Kind::Binary),
            ("c.TsCn", Kind::Data),
            ("a.gd/shade.gdshader", Kind::Other),
            ("x/x.gdextension", Kind::Other),
            ("gd", Kind::Other),
        ] {
            assert_eq!(kind(name), expected, "{name}");
        }
    }
}
