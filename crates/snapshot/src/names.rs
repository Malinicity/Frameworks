//! What a saved record calls the things of the content, and where the names it no longer has
//! went. Every core that saves by name resolves them here.

use crate::{Reader, SnapshotError, Writer};

/// Longest name a record holds, in bytes.
pub const MAX_NAME: usize = 256;

/// Why the names of a content were refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NameError {
    Empty,
    TooLong,
    /// Two things share a name, or one thing has two.
    Repeated,
    /// A name for a thing the content does not have, or not one for each part that needs one.
    Unmatched,
}

impl NameError {
    /// Whether `name` is one a record can hold.
    pub fn check(name: &str) -> Result<(), Self> {
        if name.is_empty() {
            Err(Self::Empty)
        } else if name.len() > MAX_NAME {
            Err(Self::TooLong)
        } else {
            Ok(())
        }
    }
}

/// What a saved name stands for in the content of today.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Resolved<T> {
    Found(T),
    /// A moved row drops it.
    Removed,
    /// Nothing says where it went.
    Unknown,
}

/// The moved rows of a content: old name and new name, where an empty new name removes it.
#[derive(Clone, Debug, Default)]
pub struct Moved(Vec<(Box<str>, Box<str>)>);

impl Moved {
    #[must_use]
    pub fn new(rows: &[(&str, &str)]) -> Self {
        Self(
            rows.iter()
                .map(|(old, new)| ((*old).into(), (*new).into()))
                .collect(),
        )
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// A name the content has, as `find` tells, means itself; one it lost is followed through
    /// the rows.
    pub fn follow<T>(&self, saved: &str, find: impl Fn(&str) -> Option<T>) -> Resolved<T> {
        let mut name = saved;
        // Each step follows one row, so rows that go in a circle end.
        for _ in 0..=self.0.len() {
            if let Some(found) = find(name) {
                return Resolved::Found(found);
            }
            match self.0.iter().find(|(old, _)| &**old == name) {
                Some((_, new)) if new.is_empty() => return Resolved::Removed,
                Some((_, new)) => name = new,
                None => return Resolved::Unknown,
            }
        }
        Resolved::Unknown
    }
}

/// The names of one kind of thing of a content, and the rows that moved them.
#[derive(Clone, Debug)]
pub struct Names<T> {
    held: Vec<(T, Box<str>)>,
    moved: Moved,
}

impl<T> Default for Names<T> {
    fn default() -> Self {
        Self {
            held: Vec::new(),
            moved: Moved::default(),
        }
    }
}

impl<T: Copy + Eq> Names<T> {
    /// Takes the names, or none of them when one cannot be kept.
    pub fn set(&mut self, names: &[(&str, T)]) -> Result<(), NameError> {
        let mut held: Vec<(T, Box<str>)> = Vec::with_capacity(names.len());
        for (name, id) in names {
            NameError::check(name)?;
            if held
                .iter()
                .any(|(other, known)| other == id || &**known == *name)
            {
                return Err(NameError::Repeated);
            }
            held.push((*id, (*name).into()));
        }
        self.held = held;
        Ok(())
    }

    pub fn set_moved(&mut self, rows: &[(&str, &str)]) {
        self.moved = Moved::new(rows);
    }

    /// How many moved rows there are.
    #[must_use]
    pub fn moved_len(&self) -> usize {
        self.moved.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    #[must_use]
    pub fn name(&self, id: T) -> Option<&str> {
        self.held
            .iter()
            .find(|(held, _)| *held == id)
            .map(|(_, name)| &**name)
    }

    /// What the content calls this today.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<T> {
        let found = self.held.iter().find(|(_, held)| &**held == name);
        found.map(|(id, _)| *id)
    }

    /// What a saved name stands for today.
    #[must_use]
    pub fn resolve(&self, saved: &str) -> Resolved<T> {
        self.moved.follow(saved, |name| self.find(name))
    }
}

impl Writer {
    /// Writes a name, which was checked when the content took it.
    pub fn name(&mut self, name: &str) -> Result<(), SnapshotError> {
        self.bytes(name.as_bytes())
    }
}

impl<'a> Reader<'a> {
    /// A name written by `Writer::name`, or none where an empty one was written.
    pub fn optional_name(&mut self) -> Result<Option<&'a str>, SnapshotError> {
        let name = std::str::from_utf8(self.bytes(MAX_NAME)?);
        let name = name.map_err(|_| SnapshotError::Invalid)?;
        Ok((!name.is_empty()).then_some(name))
    }

    /// A name, which a record never leaves empty.
    pub fn name(&mut self) -> Result<&'a str, SnapshotError> {
        self.optional_name()?.ok_or(SnapshotError::Invalid)
    }
}
