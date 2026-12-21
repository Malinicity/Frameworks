//! The tags a project declares, what it renamed and who owns a branch.

use super::TagError;
use std::collections::{BTreeMap, BTreeSet};

/// The longest chain of renames that is followed.
pub const MAX_REDIRECTS: usize = 64;

/// What a name means once the renames are applied. A chain that cannot be
/// followed leaves the name as it arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolution<'a> {
    Unchanged(&'a str),
    Renamed(&'a str),
    Cyclic(&'a str),
    TooDeep(&'a str),
}

impl<'a> Resolution<'a> {
    pub fn name(self) -> &'a str {
        match self {
            Self::Unchanged(name)
            | Self::Renamed(name)
            | Self::Cyclic(name)
            | Self::TooDeep(name) => name,
        }
    }
}

pub(crate) fn follow<'a>(redirects: &'a BTreeMap<String, String>, name: &'a str) -> Resolution<'a> {
    let mut current = name;
    let mut seen = Vec::new();
    while let Some(next) = redirects.get(current) {
        if seen.contains(&current) {
            return Resolution::Cyclic(name);
        }
        seen.push(current);
        if seen.len() > MAX_REDIRECTS {
            return Resolution::TooDeep(name);
        }
        current = next;
    }
    if current == name {
        Resolution::Unchanged(name)
    } else {
        Resolution::Renamed(current)
    }
}

/// Whether `name` is `branch` or lies below it.
fn under(name: &str, branch: &str) -> bool {
    name.strip_prefix(branch)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// Segments of letters and digits, each starting with a capital.
pub fn is_valid_tag(name: &str) -> bool {
    name.split('.').all(|segment| {
        let mut characters = segment.chars();
        characters
            .next()
            .is_some_and(|first| first.is_ascii_uppercase())
            && characters.all(|character| character.is_ascii_alphanumeric())
    })
}

/// Give every segment a capital, leaving the rest as written.
pub fn format_tag(name: &str) -> String {
    let mut formatted = String::with_capacity(name.len());
    for (index, segment) in name.split('.').enumerate() {
        if index > 0 {
            formatted.push('.');
        }
        let mut characters = segment.chars();
        if let Some(first) = characters.next() {
            formatted.extend(first.to_uppercase());
            formatted.push_str(characters.as_str());
        }
    }
    formatted
}

#[derive(Clone, Debug, Default)]
pub struct TagDeclarations {
    tags: BTreeSet<String>,
    redirects: BTreeMap<String, String>,
    owners: BTreeMap<String, String>,
}

impl TagDeclarations {
    /// Format a name, admit it and say what was declared.
    pub fn add(&mut self, name: &str) -> Result<String, TagError> {
        let written = name.trim_matches(|character| character <= ' ');
        if written.is_empty() {
            return Err(TagError::Empty);
        }
        let tag = format_tag(written);
        if !is_valid_tag(&tag) {
            return Err(TagError::Malformed);
        }
        if self.tags.contains(&tag) {
            return Err(TagError::Duplicate);
        }
        if let Some(owner) = self.owner_of(&tag) {
            return Err(TagError::Owned(String::from(owner)));
        }
        self.tags.insert(tag.clone());
        Ok(tag)
    }

    pub fn remove(&mut self, name: &str) -> bool {
        self.tags.remove(name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.tags.contains(name)
    }

    /// Every declared tag, in name order.
    pub fn tags(&self) -> impl Iterator<Item = &str> {
        self.tags.iter().map(String::as_str)
    }

    pub fn children<'a>(&'a self, parent: &'a str) -> impl Iterator<Item = &'a str> {
        self.tags()
            .filter(move |tag| *tag != parent && under(tag, parent))
    }

    pub fn redirect(&mut self, from: &str, to: &str) {
        self.redirects.insert(String::from(from), String::from(to));
    }

    pub(crate) fn redirects(&self) -> &BTreeMap<String, String> {
        &self.redirects
    }

    pub fn resolve<'a>(&'a self, name: &'a str) -> Resolution<'a> {
        follow(&self.redirects, name)
    }

    /// Keep a branch for its owner. An empty branch or owner claims nothing.
    pub fn restrict(&mut self, branch: &str, owner: &str) {
        if !branch.is_empty() && !owner.is_empty() {
            self.owners
                .insert(String::from(branch), String::from(owner));
        }
    }

    /// The owner of the closest branch that holds `name`.
    pub fn owner_of(&self, name: &str) -> Option<&str> {
        self.owners
            .iter()
            .filter(|(branch, _)| under(name, branch))
            .max_by_key(|(branch, _)| branch.len())
            .map(|(_, owner)| owner.as_str())
    }
}
