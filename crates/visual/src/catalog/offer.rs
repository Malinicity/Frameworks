//! A member of a catalog on its own, with everything a document needs to keep
//! it: its owner and every class and enumeration its signature mentions.

use super::{Availability, Catalog, Domain, Entry, Form, Owner, Type};
use crate::graph::DataType;
use crate::semantic::{Holding, NativeSort, Requirement};

/// What a document records of an owner, besides the members it uses.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Card {
    pub name: Box<str>,
    pub sort: NativeSort,
    pub holding: Holding,
    pub lineage: Vec<Box<str>>,
    pub required: Vec<Requirement>,
}

impl Card {
    fn of(owner: &Owner) -> Self {
        Self {
            name: owner.name.clone(),
            sort: owner.sort.clone(),
            holding: owner.holding,
            lineage: owner.lineage.clone(),
            required: owner.required.clone(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Offer {
    pub owner: Card,
    /// `None` offers the owner alone, as a type or a base.
    pub member: Option<(Box<str>, u64, Form)>,
    /// Every class the member mentions.
    pub classes: Vec<Card>,
    /// Every enumeration the member mentions.
    pub domains: Vec<Domain>,
    /// The type given to what the engine does not type.
    pub open: DataType,
}

impl Catalog {
    /// The class `name` alone, when documents may name it.
    pub fn offer_class(&self, name: &str) -> Option<Offer> {
        let owner = self.owner(name)?;
        let listed = !matches!(owner.availability, Availability::Unavailable(_));
        (listed && self.is_class(name)).then(|| Offer {
            owner: Card::of(owner),
            member: None,
            classes: Vec::new(),
            domains: Vec::new(),
            open: DataType::Text,
        })
    }

    /// `entry` of `owner`. `None` if it cannot be used.
    pub fn offer(&self, owner: &Owner, entry: &Entry) -> Option<Offer> {
        if matches!(entry.availability, Availability::Unavailable(_)) {
            return None;
        }
        let mut offer = Offer {
            owner: Card::of(owner),
            member: Some((entry.name.clone(), entry.revision, entry.form.clone())),
            classes: Vec::new(),
            domains: Vec::new(),
            open: DataType::Text,
        };
        let mut complete = true;
        for slot in entry.form.slots() {
            slot.ty.mentions(&mut |mentioned| match mentioned {
                Type::Object(name) => {
                    if offer.classes.iter().any(|class| class.name == *name) {
                        return;
                    }
                    match self.owner(name).filter(|_| self.is_class(name)) {
                        Some(owner) => offer.classes.push(Card::of(owner)),
                        None => complete = false,
                    }
                }
                Type::Enumeration(name) => {
                    if offer.domains.iter().any(|domain| domain.name == *name) {
                        return;
                    }
                    match self.domain(name) {
                        Some(domain) => offer.domains.push(domain.clone()),
                        None => complete = false,
                    }
                }
                _ => {}
            });
        }
        complete.then_some(offer)
    }
}
