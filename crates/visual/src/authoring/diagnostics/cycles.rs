//! Which members can keep each other's objects alive. A finding is about what
//! the declared types allow, not about any object that exists.

use crate::authoring::Authoring;
use crate::authoring::imports::MAX_DOCUMENTS;
use crate::document::DocumentId;
use crate::graph::{DataType, SymbolId};
use crate::semantic::{ClassSort, Holding, Import, Scope, Symbols};
use std::collections::{BTreeMap, BTreeSet};

/// A class, named the same from every document that knows it.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
enum Kin<'a> {
    Declared(DocumentId, SymbolId),
    Engine(&'a str),
}

/// The classes a value of `ty` keeps alive by holding it.
fn kept(symbols: &Symbols, ty: DataType) -> Vec<SymbolId> {
    let mut next = Vec::from([ty]);
    let mut visited = BTreeSet::new();
    let mut found = BTreeSet::new();
    while let Some(ty) = next.pop() {
        if !visited.insert(ty) {
            continue;
        }
        match ty {
            DataType::Object(class) if symbols.holding(class) == Holding::Counted => {
                found.insert(class);
            }
            DataType::List(of) | DataType::Map(_, of) => next.push(of.ty()),
            DataType::Struct(id) => {
                if let Some(held) = symbols.structure(id) {
                    next.extend(held.fields.iter().map(|field| field.ty()));
                }
            }
            _ => {}
        }
    }
    found.into_iter().collect()
}

fn kin(document: &Authoring, id: SymbolId) -> Kin<'_> {
    let symbols = &document.symbols;
    if let Some(native) = symbols.native(id) {
        return Kin::Engine(&native.name);
    }
    match symbols.import(id).and_then(Import::origin) {
        Some(origin) => Kin::Declared(origin.document, origin.symbol),
        None => Kin::Declared(document.id, id),
    }
}

/// The classes of the documents at hand and what their members keep.
pub(super) struct Keeping<'a> {
    /// The document asked about first, then the open ones it reaches.
    documents: Vec<&'a Authoring>,
    /// What the members each class declares keep alive.
    keeps: BTreeMap<Kin<'a>, Vec<Kin<'a>>>,
    /// For each class that can have instances, itself and everything they are.
    classes: Vec<BTreeSet<Kin<'a>>>,
}

impl<'a> Keeping<'a> {
    pub(super) fn of(
        first: &'a Authoring,
        open: &impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Self {
        let mut held = Self {
            documents: Vec::from([first]),
            keeps: BTreeMap::new(),
            classes: Vec::new(),
        };
        let mut next = 0;
        while let Some(current) = held.documents.get(next).copied() {
            next += 1;
            for id in current.symbols.documents() {
                let seen = held.documents.iter().any(|known| known.id == id);
                if !seen && held.documents.len() < MAX_DOCUMENTS {
                    held.documents.extend(open(id));
                }
            }
        }
        for document in held.documents.clone() {
            let symbols = &document.symbols;
            for variable in &symbols.variables {
                let Scope::Class(declaring) = variable.scope else {
                    continue;
                };
                let of = kept(symbols, variable.ty());
                let keeps = held.keeps.entry(Kin::Declared(document.id, declaring));
                keeps
                    .or_default()
                    .extend(of.into_iter().map(|id| kin(document, id)));
            }
            let built = symbols.classes.iter().filter(|class| {
                class.sort == ClassSort::Concrete && symbols.holding(class.id) == Holding::Counted
            });
            for class in built {
                let is = held.everything(document, class.id);
                held.classes.push(is);
            }
        }
        held
    }

    /// Where `id`, as `document` names it, is declared, if that is at hand.
    fn home(&self, document: &'a Authoring, id: SymbolId) -> (&'a Authoring, SymbolId) {
        let origin = document.symbols.import(id).and_then(Import::origin);
        let declared = origin.and_then(|origin| {
            let mut known = self.documents.iter();
            let home = known.find(|held| held.id == origin.document)?;
            Some((*home, origin.symbol))
        });
        match declared {
            Some(declared) => declared,
            None => (document, id),
        }
    }

    /// `id` and everything its instances are: the classes it inherits from,
    /// their interfaces and the engine's classes under them.
    fn everything(&self, document: &'a Authoring, id: SymbolId) -> BTreeSet<Kin<'a>> {
        let mut found = BTreeSet::new();
        let mut next = Vec::from([(document, id)]);
        while let Some((document, id)) = next.pop() {
            let symbols = &document.symbols;
            let is_new = found.insert(kin(document, id));
            if !is_new || symbols.native(id).is_some() {
                continue;
            }
            let lineage = symbols.engine_lineage(id).into_iter();
            found.extend(lineage.map(Kin::Engine));
            let (home, there) = self.home(document, id);
            let above = home.symbols.interfaces(there).into_iter();
            let above = above.chain(home.symbols.superclass(there));
            next.extend(above.map(|above| (home, above)));
        }
        found
    }

    /// Whether a member of type `ty`, declared by the class `owner` of the
    /// first document, can be one step of a circle of counted references.
    pub(super) fn closes(&self, owner: SymbolId, ty: DataType) -> bool {
        let Some(document) = self.documents.first().copied() else {
            return false;
        };
        let owner = Kin::Declared(document.id, owner);
        let kept = kept(&document.symbols, ty).into_iter();
        let mut next: Vec<Kin<'a>> = kept.map(|id| kin(document, id)).collect();
        let mut asked = BTreeSet::new();
        let mut reached = BTreeSet::new();
        while let Some(target) = next.pop() {
            if !asked.insert(target) {
                continue;
            }
            for (at, is) in self.classes.iter().enumerate() {
                if !is.contains(&target) || !reached.insert(at) {
                    continue;
                }
                if is.contains(&owner) {
                    return true;
                }
                let kept = is.iter().filter_map(|kin| self.keeps.get(kin));
                next.extend(kept.flatten().copied());
            }
        }
        false
    }
}
