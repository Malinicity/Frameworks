//! Tag names as numbers, each knowing its parent.

use super::TagError;
use super::declarations::{TagDeclarations, follow};
use std::collections::{BTreeMap, HashMap};
use std::iter::successors;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TagId(u32);

impl TagId {
    /// The number of the tag in its table, for a system that keeps its own
    /// dense tables by tag.
    pub fn index(self) -> u32 {
        self.0
    }
}

#[derive(Debug)]
struct Entry {
    name: Box<str>,
    parent: Option<TagId>,
}

/// Interning is setup work; gameplay speaks in [`TagId`].
#[derive(Debug)]
pub struct TagTable {
    entries: Vec<Entry>,
    ids: HashMap<Box<str>, TagId>,
    redirects: BTreeMap<String, String>,
}

impl TagTable {
    pub fn build(declarations: &TagDeclarations) -> Result<Self, TagError> {
        let mut table = Self {
            entries: Vec::new(),
            ids: HashMap::new(),
            redirects: declarations.redirects().clone(),
        };
        for tag in declarations.tags() {
            table.intern(tag)?;
        }
        Ok(table)
    }

    /// The number of a name, declared or not, under what it is called now.
    pub fn intern(&mut self, name: &str) -> Result<TagId, TagError> {
        let current = String::from(follow(&self.redirects, name).name());
        self.place(&current)
    }

    fn place(&mut self, name: &str) -> Result<TagId, TagError> {
        if name.is_empty() {
            return Err(TagError::Empty);
        }
        if let Some(id) = self.ids.get(name) {
            return Ok(*id);
        }
        let parent = match name.rsplit_once('.') {
            Some((head, _)) if !head.is_empty() => Some(self.place(head)?),
            _ => None,
        };
        // The top bit of a quest event key is the game's: a tag never reaches it.
        let id = TagId(
            u32::try_from(self.entries.len())
                .ok()
                .filter(|index| *index < 0x8000_0000)
                .ok_or(TagError::Full)?,
        );
        self.entries.push(Entry {
            name: Box::from(name),
            parent,
        });
        self.ids.insert(Box::from(name), id);
        Ok(id)
    }

    /// The number of a name already known, under what it is called now.
    pub fn find(&self, name: &str) -> Option<TagId> {
        self.ids.get(follow(&self.redirects, name).name()).copied()
    }

    pub fn name(&self, tag: TagId) -> Option<&str> {
        self.entries.get(tag.0 as usize).map(|entry| &*entry.name)
    }

    /// The tag itself, then its ancestors from the nearest.
    pub fn family(&self, tag: TagId) -> impl Iterator<Item = TagId> + '_ {
        successors(Some(tag), |member| {
            self.entries.get(member.0 as usize)?.parent
        })
    }

    pub fn is_a(&self, tag: TagId, ancestor: TagId) -> bool {
        self.family(tag).any(|member| member == ancestor)
    }

    /// Whether any of `held` is `wanted` or lies below it.
    pub fn any_is_a(&self, held: &[TagId], wanted: TagId) -> bool {
        held.iter().any(|tag| self.is_a(*tag, wanted))
    }
}
