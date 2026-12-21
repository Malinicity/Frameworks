//! The names both ends share, so that they travel as numbers.

use crate::values::string_hash;
use std::collections::BTreeSet;
use std::rc::Rc;

#[derive(Debug, Default)]
pub struct NameTable {
    names: Vec<Rc<str>>,
    fingerprint: u32,
}

impl NameTable {
    pub fn of<'a>(listed: impl IntoIterator<Item = &'a str>) -> Self {
        let sorted: BTreeSet<&str> = listed.into_iter().filter(|name| !name.is_empty()).collect();
        let mut joined = String::new();
        for (position, name) in sorted.iter().enumerate() {
            if position > 0 {
                joined.push('\n');
            }
            joined.push_str(name);
        }
        Self {
            fingerprint: string_hash(&joined),
            names: sorted.into_iter().map(Rc::from).collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.names.binary_search_by(|held| (**held).cmp(name)).ok()
    }

    pub fn name_at(&self, position: usize) -> Option<&Rc<str>> {
        self.names.get(position)
    }

    /// Tells two tables apart before any number is trusted.
    pub fn fingerprint(&self) -> u32 {
        self.fingerprint
    }
}
