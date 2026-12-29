//! The real signatures of the engine, as data.
//!
//! A catalog is an immutable snapshot of what one engine offers: every class,
//! singleton, value type and free function with the exact signature of its
//! members, and the reason of each one that cannot be used. It performs no IO
//! and is never needed to compile: a document keeps what it uses.

mod describe;
mod offer;
mod search;
mod text;

pub use describe::{
    Availability, Default, Domain, Entry, Form, Owner, Parameter, Slot, Type, Unavailable,
};
pub use offer::{Card, Offer};
pub use search::{Dragged, Found, Index, MAX_FOUND, Wanted};
pub use text::{CatalogError, READER, read, write};

use crate::semantic::{MAX_DOMAIN, NativeSort};

/// The owner of the functions and constants that belong to no class.
pub const GLOBAL: &str = "@GlobalScope";
/// What the engine calls its text.
pub const TEXT: &str = "String";

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Catalog {
    /// What the engine calls itself, version included.
    engine: Box<str>,
    /// Ascending by name.
    owners: Vec<Owner>,
    /// Ascending by name.
    domains: Vec<Domain>,
}

impl Catalog {
    /// Put the parts of a snapshot in its canonical order. `None` if a name is
    /// repeated or a domain has more cases than a document can hold.
    pub fn new(engine: &str, mut owners: Vec<Owner>, mut domains: Vec<Domain>) -> Option<Self> {
        for owner in &mut owners {
            owner.members.sort_by(|a, b| a.name.cmp(&b.name));
        }
        owners.sort_by(|a, b| a.name.cmp(&b.name));
        domains.sort_by(|a, b| a.name.cmp(&b.name));
        let distinct = owners.is_sorted_by(|a, b| a.name < b.name)
            && domains.is_sorted_by(|a, b| a.name < b.name)
            && domains
                .iter()
                .all(|domain| domain.cases.len() <= MAX_DOMAIN);
        distinct.then(|| Self {
            engine: engine.into(),
            owners,
            domains,
        })
    }

    /// This catalog with what `other` has and it has not.
    pub fn joined(mut self, other: &Self) -> Self {
        for owner in &other.owners {
            let at = self
                .owners
                .binary_search_by(|held| held.name.cmp(&owner.name));
            if let Err(at) = at {
                self.owners.insert(at, owner.clone());
            }
        }
        // Without them a member that takes or gives one could not be offered again.
        for domain in &other.domains {
            let at = self
                .domains
                .binary_search_by(|held| held.name.cmp(&domain.name));
            if let Err(at) = at {
                self.domains.insert(at, domain.clone());
            }
        }
        self
    }

    pub fn engine(&self) -> &str {
        &self.engine
    }

    pub fn owners(&self) -> &[Owner] {
        &self.owners
    }

    pub fn domains(&self) -> &[Domain] {
        &self.domains
    }

    pub fn owner(&self, name: &str) -> Option<&Owner> {
        let at = self
            .owners
            .binary_search_by(|owner| (*owner.name).cmp(name));
        self.owners.get(at.ok()?)
    }

    pub fn domain(&self, name: &str) -> Option<&Domain> {
        let at = self.domains.binary_search_by(|item| (*item.name).cmp(name));
        self.domains.get(at.ok()?)
    }

    /// The owner called `name` and those it inherits from, nearest first.
    pub fn lineage(&self, name: &str) -> impl Iterator<Item = &Owner> {
        let first = self.owner(name);
        let above = first.into_iter().flat_map(|owner| &owner.lineage);
        first
            .into_iter()
            .chain(above.filter_map(|name| self.owner(name)))
    }

    /// The member `name` of `owner` or of the nearest class above that has it,
    /// with the one that declares it. `form` tells apart a property and a
    /// method of one name.
    pub fn member(
        &self,
        owner: &str,
        name: &str,
        form: impl Fn(&Form) -> bool,
    ) -> Option<(&Owner, &Entry)> {
        self.lineage(owner).find_map(|owner| {
            let mut held = owner.named(name);
            Some((owner, held.find(|entry| form(&entry.form))?))
        })
    }

    /// Whether a value typed as the class `from` can be used as `to`.
    pub fn inherits(&self, from: &str, to: &str) -> bool {
        self.lineage(from).any(|owner| &*owner.name == to)
    }

    /// Whether `name` is a class whose instances a document can refer to.
    pub fn is_class(&self, name: &str) -> bool {
        let owner = self.owner(name);
        owner.is_some_and(|owner| {
            matches!(owner.sort, NativeSort::Class | NativeSort::Script { .. })
        })
    }
}
