//! Finding members by what an author types and by the pin they come from.
//!
//! The index holds one normalized line per member, built once for a snapshot.
//! A search never copies a descriptor and gives a bounded number of results.

use super::{Availability, Catalog, Entry, Form, Owner, Slot, Type};
use crate::graph::DataType;
use crate::semantic::NativeSort;

/// Most results one search gives.
pub const MAX_FOUND: usize = 200;

/// What a word that is a whole name scores.
const EXACT: usize = 40;
/// How a class typed in full fits, above anything its members can.
const NAMED: usize = 100;

/// Where a member is: the position of its owner and its own there.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct Place {
    owner: usize,
    /// None for the owner itself.
    member: Option<usize>,
}

/// The searchable names of one snapshot.
#[derive(Clone, Debug, Default)]
pub struct Index {
    /// Every line, one after another.
    text: String,
    lines: Vec<(std::ops::Range<usize>, Place)>,
}

/// What the pin being dragged gives or takes.
#[derive(Clone, Copy, Debug)]
pub enum Dragged<'a> {
    /// An object whose engine classes are these, nearest first.
    Object(&'a [&'a str]),
    /// A case of the engine's enumeration of this name.
    Case(&'a str),
    /// A value of a type that mentions no declaration.
    Value(DataType),
}

/// What a search is made from.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wanted<'a> {
    /// What was typed. Every word of it must be found.
    pub text: &'a str,
    /// The engine classes of the class being edited, nearest first.
    pub context: &'a [&'a str],
    pub pin: Option<Dragged<'a>>,
    /// Whether that pin takes a value, so that what is wanted must give one.
    pub gives: bool,
    /// Only the classes themselves, for what nothing but a class answers.
    pub classes: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Found<'c> {
    pub owner: &'c Owner,
    /// None for a class on its own, as a type or a base.
    pub entry: Option<&'c Entry>,
    /// Higher is better.
    pub rank: usize,
}

/// Whether instances of it are objects.
const fn is_object(owner: &Owner) -> bool {
    matches!(owner.sort, NativeSort::Class | NativeSort::Script { .. })
}

/// A name as it is compared: lower case, without separators.
fn normalized(text: &str, out: &mut String) {
    let kept = text.chars().filter(|next| next.is_alphanumeric());
    out.extend(kept.flat_map(char::to_lowercase));
}

impl Index {
    pub fn of(catalog: &Catalog) -> Self {
        let mut index = Self::default();
        for (at, owner) in catalog.owners().iter().enumerate() {
            if is_object(owner) {
                let member = None;
                index.line(&owner.name, "", Place { owner: at, member });
            }
            for (member, entry) in owner.members.iter().enumerate() {
                let member = Some(member);
                let place = Place { owner: at, member };
                index.line(&entry.name, &owner.name, place);
            }
        }
        index
    }

    fn line(&mut self, name: &str, owner: &str, place: Place) {
        let start = self.text.len();
        normalized(name, &mut self.text);
        self.text.push(' ');
        normalized(owner, &mut self.text);
        self.lines.push((start..self.text.len(), place));
    }

    /// The members that answer `wanted`, best first.
    pub fn search<'c>(&self, catalog: &'c Catalog, wanted: &Wanted<'_>) -> Vec<Found<'c>> {
        let words = wanted.text.split_whitespace().map(|word| {
            let mut out = String::new();
            normalized(word, &mut out);
            out
        });
        let words: Vec<String> = words.filter(|word| !word.is_empty()).collect();
        let resolved = |place: Place| {
            let owner = catalog.owners().get(place.owner)?;
            let entry = match place.member {
                Some(member) => Some(owner.members.get(member)?),
                None => None,
            };
            Some((owner, entry))
        };
        let answers = self.lines.iter().filter_map(|(range, place)| {
            let text = matched(self.text.get(range.clone())?, &words)?;
            let (owner, entry) = resolved(*place)?;
            let fit = match entry {
                Some(_) if wanted.classes => return None,
                Some(entry) => fit(catalog, (owner, entry), wanted)?,
                // A class typed in full comes before any member.
                None if wanted.pin.is_none() && words.len() == 1 && text == EXACT => NAMED,
                None if wanted.pin.is_none() && !words.is_empty() => 20,
                None => return None,
            };
            Some((fit + text, *place))
        });
        let mut found: Vec<(usize, Place)> = answers.collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        found.truncate(MAX_FOUND);
        let found = found.into_iter().filter_map(|(rank, place)| {
            let (owner, entry) = resolved(place)?;
            Some(Found { owner, entry, rank })
        });
        found.collect()
    }
}

/// How well `line`, a member and its owner, answers `words`.
fn matched(line: &str, words: &[String]) -> Option<usize> {
    let (member, _) = line.split_once(' ')?;
    let mut score = 0;
    for word in words {
        score += if member == word {
            EXACT
        } else if member.starts_with(word.as_str()) {
            25
        } else if member.contains(word.as_str()) {
            12
        } else if line.contains(word.as_str()) {
            4
        } else {
            return None;
        };
    }
    Some(score)
}

/// How well a member fits where it would be used. `None` if it cannot be
/// connected to the pin being dragged.
fn fit(catalog: &Catalog, (owner, entry): (&Owner, &Entry), wanted: &Wanted<'_>) -> Option<usize> {
    let depth = |names: &[&str]| {
        let at = names.iter().position(|name| *name == &*owner.name)?;
        Some(60_usize.saturating_sub(at * 6))
    };
    // What the class being written already has is closer than anything else.
    let near = || depth(wanted.context).into_iter().sum::<usize>();
    let fit = match wanted.pin {
        None => near(),
        Some(pin) if wanted.gives => {
            if !given(catalog, entry, pin) {
                return None;
            }
            30 + near()
        }
        Some(Dragged::Object(names)) => match depth(names) {
            Some(depth) if is_object(owner) => 100 + depth,
            _ if takes(entry, |slot| object_in(slot, names)) => 30,
            _ => return None,
        },
        Some(Dragged::Case(name)) => {
            let takes = takes(
                entry,
                |slot| matches!(&slot.ty, Type::Enumeration(held) if &**held == name),
            );
            if !takes {
                return None;
            }
            30 + near()
        }
        Some(Dragged::Value(ty)) => {
            if owner.sort == NativeSort::Builtin && of_value(owner, ty) {
                100
            } else if takes(entry, |slot| slot.ty == Type::Plain(ty)) {
                30 + near()
            } else {
                return None;
            }
        }
    };
    let usable = match entry.availability {
        Availability::Available => 20,
        Availability::Editor => 5,
        Availability::Unavailable(_) => 0,
    };
    Some(fit + usable)
}

fn of_value(owner: &Owner, ty: DataType) -> bool {
    match ty {
        DataType::Builtin(of) => &*owner.name == of.label(),
        DataType::Text => &*owner.name == super::TEXT,
        _ => false,
    }
}

/// Whether `entry` gives a value that `pin` takes.
fn given(catalog: &Catalog, entry: &Entry, pin: Dragged<'_>) -> bool {
    let slot = match &entry.form {
        Form::Method { output, .. } => output.as_ref(),
        Form::Property { slot, .. } => Some(slot),
        Form::Constant(held) => {
            return matches!(pin, Dragged::Value(ty) if held.data_type() == ty);
        }
        Form::Signal { .. } => None,
    };
    slot.is_some_and(|slot| match (pin, &slot.ty) {
        (Dragged::Value(wanted), Type::Plain(ty)) => *ty == wanted,
        (Dragged::Case(wanted), Type::Enumeration(name)) => &**name == wanted,
        (Dragged::Object([wanted, ..]), Type::Object(class)) => catalog.inherits(class, wanted),
        _ => false,
    })
}

fn takes(entry: &Entry, fits: impl Fn(&Slot) -> bool) -> bool {
    match &entry.form {
        Form::Method { inputs, .. } => inputs.iter().any(|port| fits(&port.slot)),
        Form::Property { slot, setter, .. } => !setter.is_empty() && fits(slot),
        Form::Signal { .. } | Form::Constant(_) => false,
    }
}

fn object_in(slot: &Slot, names: &[&str]) -> bool {
    let Type::Object(class) = &slot.ty else {
        return false;
    };
    names.contains(&&**class)
}
