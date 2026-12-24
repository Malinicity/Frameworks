//! One manifest, read strictly: every section, attribute and field is one that is known, once,
//! and of the form it must have.

use super::{ClassNote, Dependency, Manifest, MemberNote, Place, Told, Version};
use crate::project::{Entry, Section, Text, listed, unquoted};
use crate::store::StoreError;
use std::collections::BTreeMap;
use visual::semantic::MAX_NATIVE_NAME;

const PIN: &str = "pin/";
const READ_ONLY: &str = "read-only";
const IDENTITY: usize = 128;
const LABEL: usize = 80;
const CATEGORY: usize = 120;
const HELP: usize = 2_000;
const PROVENANCE: usize = 300;
const CONSTRAINT: usize = 200;
const SIGNATURE: usize = 600;

/// The values of one section or header, taken one by one; what is left is unknown.
struct Fields<'t> {
    file: &'t str,
    /// Where the section starts.
    head: usize,
    held: BTreeMap<&'t str, (&'t str, usize)>,
}

impl<'t> Fields<'t> {
    fn of(
        (file, text): (&'t str, &'t Text),
        head: usize,
        entries: &'t [Entry],
    ) -> Result<Self, StoreError> {
        let mut held = BTreeMap::new();
        for entry in entries {
            let key = text.at(&entry.key);
            let line = text.line(&entry.key);
            if held.insert(key, (text.at(&entry.value), line)).is_some() {
                let place = Place {
                    file: file.to_owned(),
                    line,
                };
                return Err(place.refuse(&["written twice: ", key]));
            }
        }
        Ok(Self { file, head, held })
    }

    fn place(&self, line: usize) -> Place {
        Place {
            file: self.file.to_owned(),
            line,
        }
    }

    /// A text between quotes that `admits` takes.
    fn read(
        &self,
        key: &str,
        (raw, line): (&str, usize),
        admits: impl Fn(&str) -> bool,
    ) -> Result<String, StoreError> {
        let held = string(raw).filter(|held| admits(held));
        held.ok_or_else(|| self.place(line).refuse(&["not a valid value of ", key]))
    }

    fn optional(
        &mut self,
        key: &str,
        admits: impl Fn(&str) -> bool,
    ) -> Result<Option<String>, StoreError> {
        let held = self.held.remove(key);
        held.map(|held| self.read(key, held, admits)).transpose()
    }

    fn required(&mut self, key: &str, admits: impl Fn(&str) -> bool) -> Result<String, StoreError> {
        let held = self.optional(key, admits)?;
        held.ok_or_else(|| self.place(self.head).refuse(&["missing: ", key]))
    }

    fn version(&mut self, key: &str) -> Result<Option<Version>, StoreError> {
        let held = self.optional(key, |held| Version::of(held).is_some())?;
        Ok(held.as_deref().and_then(Version::of))
    }

    fn needed_version(&mut self, key: &str) -> Result<Version, StoreError> {
        let held = self.version(key)?;
        held.ok_or_else(|| self.place(self.head).refuse(&["missing: ", key]))
    }

    fn told(&mut self) -> Result<Told, StoreError> {
        Ok(Told {
            label: self.optional("label", |held| line(held, LABEL))?,
            category: self.optional("category", category)?,
            help: self.optional("help", |held| prose(held, HELP))?,
        })
    }

    /// Refuse what was not taken.
    fn end(self) -> Result<(), StoreError> {
        let first = self.held.iter().min_by_key(|(_, (_, line))| *line);
        match first {
            Some((key, (_, line))) => Err(self.place(*line).refuse(&["unknown: ", key])),
            None => Ok(()),
        }
    }
}

/// What stands between quotes, when the value is that and nothing else.
fn string(raw: &str) -> Option<String> {
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    let mut escaped = false;
    for letter in inner.chars() {
        if letter == '"' && !escaped {
            return None;
        }
        escaped = letter == '\\' && !escaped;
    }
    unquoted(raw)
}

fn line(held: &str, most: usize) -> bool {
    !held.trim().is_empty() && held.len() <= most && !held.chars().any(char::is_control)
}

fn prose(held: &str, most: usize) -> bool {
    let odd = |next: char| next.is_control() && next != '\n';
    !held.trim().is_empty() && held.len() <= most && !held.chars().any(odd)
}

fn category(held: &str) -> bool {
    line(held, CATEGORY) && held.split('/').all(|part| !part.trim().is_empty())
}

/// A name the engine can give a class, a member or a pin.
fn name(held: &str) -> bool {
    let first = held.bytes().next();
    first.is_some_and(|byte| byte == b'_' || byte.is_ascii_alphabetic())
        && held.len() <= MAX_NATIVE_NAME
        && held
            .bytes()
            .all(|byte| byte == b'_' || byte.is_ascii_alphanumeric())
}

/// The name of an extension. It is never used as a path.
fn identity(held: &str) -> bool {
    let first = held.bytes().next();
    first.is_some_and(|byte| byte.is_ascii_alphanumeric())
        && held.len() <= IDENTITY
        && !held.contains("..")
        && held
            .bytes()
            .all(|byte| matches!(byte, b'.' | b'-' | b'_') || byte.is_ascii_alphanumeric())
}

/// `identity` or `identity>=version`.
fn dependency(held: &str, place: &Place) -> Option<Dependency> {
    let (needed, minimum) = match held.split_once(">=") {
        Some((needed, low)) => (needed, Some(Version::of(low)?)),
        None => (held, None),
    };
    identity(needed).then(|| Dependency {
        identity: needed.to_owned(),
        minimum,
        place: place.clone(),
    })
}

fn extension(mut fields: Fields<'_>) -> Result<Manifest, StoreError> {
    let place = fields.place(fields.head);
    let identity = fields.required("identity", identity)?;
    let provenance = fields.required("provenance", |held| line(held, PROVENANCE))?;
    let version = fields.needed_version("version")?;
    let minimum = fields.needed_version("compatibility_minimum")?;
    let maximum = fields.version("compatibility_maximum")?;
    let mut dependencies = Vec::new();
    if let Some((raw, line)) = fields.held.remove("dependencies") {
        let at = fields.place(line);
        let names = listed(raw);
        let names = names.ok_or_else(|| at.refuse(&["not a PackedStringArray: dependencies"]))?;
        for held in names {
            let needed = dependency(&held, &at);
            dependencies.push(needed.ok_or_else(|| at.refuse(&["not a dependency: ", &held]))?);
        }
    }
    fields.end()?;
    Ok(Manifest {
        identity,
        provenance,
        version,
        minimum,
        maximum,
        dependencies,
        classes: Vec::new(),
        members: Vec::new(),
        place,
    })
}

fn class(mut header: Fields<'_>, mut fields: Fields<'_>) -> Result<ClassNote, StoreError> {
    let place = header.place(header.head);
    let name = header.required("name", name)?;
    header.end()?;
    let told = fields.told()?;
    fields.end()?;
    Ok(ClassNote { name, told, place })
}

fn member(mut header: Fields<'_>, mut fields: Fields<'_>) -> Result<MemberNote, StoreError> {
    let place = header.place(header.head);
    let class = header.required("class", name)?;
    let member = header.required("name", name)?;
    header.end()?;
    let told = fields.told()?;
    let signature = fields.optional("signature", |held| line(held, SIGNATURE))?;
    let read_only = fields.optional("effect", |held| held == READ_ONLY)?;
    let keys: Vec<&str> = fields.held.keys().copied().collect();
    let mut pins = Vec::new();
    for key in keys {
        let Some(pin) = key.strip_prefix(PIN).filter(|pin| name(pin)) else {
            continue;
        };
        let constraint = fields.required(key, |held| line(held, CONSTRAINT))?;
        pins.push((pin.to_owned(), constraint));
    }
    fields.end()?;
    Ok(MemberNote {
        class,
        name: member,
        told,
        signature,
        read_only: read_only.is_some(),
        pins,
        place,
    })
}

/// Whether nothing but a comment follows the header of `section` on its last line.
fn closed(text: &Text, section: &Section) -> bool {
    let attributes = section.attributes.last();
    let end = attributes.map_or(section.tag.end, |held| held.value.end);
    let rest = text.source.get(end..).map_or("", str::trim_start);
    let after = rest.strip_prefix(']');
    let after = after.map(|after| after.lines().next().map_or("", str::trim));
    after.is_some_and(|after| after.is_empty() || after.starts_with(';'))
}

/// The manifest called `file` whose text is `source`.
pub(super) fn manifest(file: &str, source: String) -> Result<Manifest, StoreError> {
    let at = |line| Place {
        file: file.to_owned(),
        line,
    };
    let text = Text::read(source).map_err(|broken| at(broken.0).refuse(&["it cannot be read"]))?;
    let mut sections = text.sections.iter();
    let outside = sections.next().and_then(|held| held.entries.first());
    if let Some(entry) = outside {
        let line = text.line(&entry.key);
        return Err(at(line).refuse(&["an entry outside every section"]));
    }
    let mut found: Option<Manifest> = None;
    let (mut classes, mut members) = (Vec::new(), Vec::new());
    for section in sections {
        let line = text.line(&section.tag);
        if !closed(&text, section) {
            return Err(at(line).refuse(&["text after a section header"]));
        }
        let header = Fields::of((file, &text), line, &section.attributes)?;
        let fields = Fields::of((file, &text), line, &section.entries)?;
        match text.tag(section) {
            "extension" => {
                header.end()?;
                if found.replace(extension(fields)?).is_some() {
                    return Err(at(line).refuse(&["written twice: [extension]"]));
                }
            }
            "class" => classes.push(class(header, fields)?),
            "member" => members.push(member(header, fields)?),
            other => return Err(at(line).refuse(&["unknown section: ", other])),
        }
    }
    let found = found.ok_or_else(|| at(1).refuse(&["missing: [extension]"]))?;
    Ok(Manifest {
        classes,
        members,
        ..found
    })
}
