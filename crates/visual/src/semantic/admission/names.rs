//! The naming policy of declarations.
//!
//! Nothing shadows. Document members share one namespace. The members of a
//! class share that class's namespace together with what it inherits, except
//! private members and functions it explicitly overrides, and may not repeat a
//! document name. Parameters, results and locals of a function may not repeat
//! a name visible from its body. Fields, cases, signal parameters and tunnels
//! are unique within their own declaration.

use super::SymbolError;
use crate::document::{GraphId, same_name};
use crate::graph::SymbolId;
use crate::semantic::{Content, Scope, Symbols, Visibility, unqualified};

/// The canonical rule for declared names: a letter or `_`, then letters,
/// digits or `_`, at most 64 characters, and not `_` alone.
pub fn valid_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    (first.is_alphabetic() || first == '_')
        && name != "_"
        && name.chars().count() <= 64
        && characters.all(|next| next.is_alphanumeric() || next == '_')
}

/// A name in some namespace, with the declaration that holds it.
type Named<'a> = (&'a str, SymbolId);

/// A rule of naming that does not hold, and the names it is about: the one
/// refused, or the one already there and then the one that repeats it.
pub(super) struct Fault<'a> {
    pub error: SymbolError,
    pub names: Option<(&'a str, Option<&'a str>)>,
}

impl<'a> Fault<'a> {
    const fn invalid(name: &'a str) -> Self {
        Self {
            error: SymbolError::InvalidName,
            names: Some((name, None)),
        }
    }

    const fn taken(there: &'a str, again: &'a str) -> Self {
        Self {
            error: SymbolError::NameTaken,
            names: Some((there, Some(again))),
        }
    }
}

impl From<SymbolError> for Fault<'_> {
    fn from(error: SymbolError) -> Self {
        Self { error, names: None }
    }
}

fn distinct<'a>(names: impl Iterator<Item = &'a str>) -> Result<(), Fault<'a>> {
    let mut seen: Vec<&str> = Vec::new();
    for name in names {
        if !valid_identifier(name) {
            return Err(Fault::invalid(name));
        }
        if let Some(there) = seen.iter().find(|other| same_name(other, name)) {
            return Err(Fault::taken(there, name));
        }
        seen.push(name);
    }
    Ok(())
}

/// Declared names with the graph-derived ones resolved once.
struct Index<'a> {
    document: Vec<&'a str>,
    /// Every class member, with its owner.
    members: Vec<(SymbolId, Named<'a>)>,
}

impl<'x> Index<'x> {
    fn of<'a: 'x>(
        symbols: &'x Symbols,
        graph_name: &impl Fn(GraphId) -> Option<&'a str>,
    ) -> Result<Self, SymbolError> {
        let mut index = Self {
            document: Vec::new(),
            members: Vec::new(),
        };
        for function in &symbols.functions {
            let full = graph_name(function.graph).ok_or(SymbolError::MissingGraph)?;
            let name = unqualified(full);
            if !valid_identifier(name) {
                return Err(SymbolError::FunctionName);
            }
            let Some(owner) = function.owner else {
                if full != name {
                    return Err(SymbolError::FunctionName);
                }
                index.document.push(name);
                continue;
            };
            let class = symbols.class(owner).ok_or(SymbolError::MissingClass)?;
            let prefix = full.strip_suffix(name);
            if prefix.and_then(|rest| rest.strip_suffix('.')) != Some(&*class.name) {
                return Err(SymbolError::FunctionName);
            }
            index.members.push((owner, (name, function.id)));
        }
        for item in symbols.macros.iter().filter(|item| item.parent.is_none()) {
            let name = graph_name(item.graph).ok_or(SymbolError::MissingGraph)?;
            if !valid_identifier(name) {
                return Err(SymbolError::MacroName);
            }
            index.document.push(name);
        }
        for variable in &symbols.variables {
            match variable.scope {
                Scope::Member => index.document.push(&variable.name),
                Scope::Class(owner) => index.members.push((owner, (&*variable.name, variable.id))),
                Scope::Local(_) => {}
            }
        }
        for signal in &symbols.signals {
            match signal.owner {
                None => index.document.push(&signal.name),
                Some(owner) => index.members.push((owner, (&*signal.name, signal.id))),
            }
        }
        for held in &symbols.contents {
            match held.owner() {
                None => index.document.push(&held.name),
                Some(owner) => index.members.push((owner, (&*held.name, held.id))),
            }
        }
        let document = &mut index.document;
        document.extend(symbols.structures.iter().map(|item| &*item.name));
        let enumerations = symbols
            .enumerations
            .iter()
            .filter(|item| !item.source.is_engine());
        document.extend(enumerations.map(|item| &*item.name));
        document.extend(symbols.classes.iter().map(|item| &*item.name));
        document.extend(symbols.imports.iter().map(|item| &*item.name));
        Ok(index)
    }

    /// The members visible by name inside `class`: its own, and what it
    /// inherits that is not private.
    fn visible_in<'s>(
        &'s self,
        symbols: &'s Symbols,
        class: SymbolId,
    ) -> impl Iterator<Item = Named<'x>> + 's {
        symbols.lineage(class).flat_map(move |step| {
            let own = self.members.iter().filter(move |(owner, _)| *owner == step);
            own.filter(move |(_, (_, id))| {
                let inherited = step != class;
                let private = symbols
                    .membership(*id)
                    .is_some_and(|(_, visibility)| visibility == Visibility::Private);
                !(inherited && private)
            })
            .map(|(_, named)| *named)
        })
    }
}

impl Symbols {
    /// The names a parameter or result of a new function cannot take: what
    /// the document declares and, for a method, what its class shows it.
    pub(crate) fn names_visible<'x, 'a: 'x>(
        &'x self,
        owner: Option<SymbolId>,
        graph_name: &impl Fn(GraphId) -> Option<&'a str>,
    ) -> Result<Vec<Box<str>>, SymbolError> {
        let index = Index::of(self, graph_name)?;
        let mut names: Vec<Box<str>> = index.document.iter().map(|name| Box::from(*name)).collect();
        if let Some(class) = owner {
            let members = index.visible_in(self, class);
            names.extend(members.map(|(name, _)| Box::from(name)));
        }
        Ok(names)
    }

    pub(super) fn admit_names<'x, 'a: 'x>(
        &'x self,
        graph_name: &impl Fn(GraphId) -> Option<&'a str>,
    ) -> Result<(), Fault<'x>> {
        let index = Index::of(self, graph_name)?;
        distinct(index.document.iter().copied())?;
        let held = |name: &str| {
            let mut names = index.document.iter().copied();
            names.find(|other| same_name(other, name))
        };
        for (owner, (name, id)) in &index.members {
            if !valid_identifier(name) {
                return Err(Fault::invalid(name));
            }
            if let Some(there) = held(name) {
                return Err(Fault::taken(there, name));
            }
            let overridden = self.function(*id).and_then(|function| function.overrides);
            let taken = index.visible_in(self, *owner).find(|&(other, holder)| {
                holder != *id && same_name(other, name) && !self.replaces(holder, overridden)
            });
            if let Some((there, _)) = taken {
                return Err(Fault::taken(there, name));
            }
        }
        for structure in &self.structures {
            distinct(structure.fields.iter().map(|field| &*field.name))?;
        }
        for enumeration in &self.enumerations {
            distinct(enumeration.cases.iter().map(|case| &*case.name))?;
        }
        for signal in &self.signals {
            distinct(signal.parameters.iter().map(|port| &*port.name))?;
        }
        for held in self.contents.iter().filter_map(Content::timeline) {
            distinct(held.tracks.iter().map(|track| &*track.name))?;
        }
        for item in &self.macros {
            distinct(item.inputs.iter().map(|tunnel| &*tunnel.name))?;
            distinct(item.outputs.iter().map(|tunnel| &*tunnel.name))?;
        }
        for function in &self.functions {
            let ports = function.inputs.iter().chain(&function.outputs);
            let names: Vec<&str> = ports
                .map(|port| &*port.name)
                .chain(self.locals(function.id).map(|local| &*local.name))
                .collect();
            for name in names.iter().copied() {
                let member = function.owner.and_then(|class| {
                    let mut shown = index.visible_in(self, class);
                    shown.find(|(other, _)| same_name(other, name))
                });
                if let Some(there) = held(name).or(member.map(|(other, _)| other)) {
                    return Err(Fault::taken(there, name));
                }
            }
            distinct(names.into_iter())?;
        }
        Ok(())
    }

    /// Whether `function` is replaced, directly or in turn, by the chain of
    /// overrides that starts at `overridden`.
    fn replaces(&self, function: SymbolId, overridden: Option<SymbolId>) -> bool {
        let mut next = overridden;
        for _ in 0..self.functions.len() {
            match next {
                Some(id) if id == function => return true,
                Some(id) => next = self.function(id).and_then(|item| item.overrides),
                None => return false,
            }
        }
        false
    }
}
