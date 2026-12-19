//! The classes of the project together: which inherits from which, which
//! function each runs, and which classes an object may turn out to be of.
//!
//! The project is closed when it is compiled, so all of it is known: a class
//! is generated whole, with what it inherits, and an object whose class is
//! only known when it runs is one of a listed few.

use super::doc::Doc;
use crate::input::Input;
use crate::ir::Qual;
use crate::origin::Origin;
use crate::refusal::{Reason, Refusal, Unsupported};
use std::collections::BTreeMap;
use visual::graph::SymbolId;
use visual::semantic::{Class, ClassSort, Dispatch, Function, Remote, unqualified};

/// A class with the document that declares it.
pub(super) struct Kin<'a> {
    pub doc: Doc<'a>,
    pub declared: &'a Class,
    base: Option<Qual>,
    implements: Vec<Qual>,
}

/// A method with the document and the class that declare it.
#[derive(Clone, Copy)]
pub(super) struct Method<'a> {
    pub doc: Doc<'a>,
    pub declared: &'a Function,
    pub class: Qual,
    /// The one of another class of the project it replaces.
    over: Option<Qual>,
}

#[derive(Default)]
pub(super) struct Family<'a> {
    kin: BTreeMap<Qual, Kin<'a>>,
    methods: BTreeMap<Qual, Method<'a>>,
    /// The methods each class declares.
    own: BTreeMap<Qual, Vec<Qual>>,
    among: BTreeMap<Qual, Vec<Qual>>,
}

/// Whether two methods stand for the same thing a class does.
type Slot<'a> = (Qual, Option<&'a str>);

impl<'a> Family<'a> {
    pub fn of(
        input: &Input<'a>,
        doc: impl Fn(&'a visual::authoring::Authoring) -> Doc<'a>,
    ) -> Result<Self, Refusal> {
        let mut family = Self::default();
        for authoring in input.documents() {
            let doc = doc(authoring);
            let symbols = doc.symbols();
            for declared in &symbols.classes {
                let base = declared.base.filter(|id| symbols.native(*id).is_none());
                let base = base.map(|id| doc.class(id));
                let kin = Kin {
                    doc,
                    declared,
                    base,
                    implements: declared
                        .implements
                        .iter()
                        .map(|id| doc.class(*id))
                        .collect(),
                };
                family.kin.insert(doc.qual(declared.id), kin);
            }
            for declared in &symbols.functions {
                let Some(owner) = declared.runs_for() else {
                    continue;
                };
                let over = declared.overrides;
                let over = over.filter(|id| symbols.native_member(*id).is_none());
                let method = Method {
                    doc,
                    declared,
                    class: doc.qual(owner),
                    over: over.map(|id| doc.member(id)),
                };
                let id = doc.qual(declared.id);
                family.own.entry(method.class).or_default().push(id);
                family.methods.insert(id, method);
            }
        }
        family.settle()?;
        Ok(family)
    }

    /// Follow every class to its root, which is where a circle shows.
    fn settle(&mut self) -> Result<(), Refusal> {
        let mut among: BTreeMap<Qual, Vec<Qual>> = BTreeMap::new();
        for (id, kin) in &self.kin {
            let lineage = self.lineage(*id);
            let whole = match lineage.last().and_then(|last| self.kin.get(last)) {
                Some(root) => root.base.is_none(),
                None => false,
            };
            if !whole {
                let origin = Origin::declaration(kin.doc.authoring.id(), kin.declared.id);
                let why = Reason::Unsupported(Unsupported::Inheritance);
                return Err(Refusal::at(why, origin));
            }
            for above in lineage.into_iter().chain(self.interfaces(*id)) {
                let held = among.entry(above).or_default();
                if kin.declared.sort != ClassSort::Concrete {
                    continue;
                }
                // The class itself first: it is what an object of it most often is.
                if above == *id {
                    held.insert(0, *id);
                } else {
                    held.push(*id);
                }
            }
        }
        self.among = among;
        Ok(())
    }

    pub fn kin(&self, class: Qual) -> Option<&Kin<'a>> {
        self.kin.get(&class)
    }

    pub fn every(&self) -> impl Iterator<Item = &Kin<'a>> {
        self.kin.values()
    }

    pub fn method(&self, id: Qual) -> Option<&Method<'a>> {
        self.methods.get(&id)
    }

    /// `class` and what it inherits from in the project, nearest first.
    pub fn lineage(&self, class: Qual) -> Vec<Qual> {
        let mut found: Vec<Qual> = Vec::new();
        let mut next = Some(class);
        while let Some(id) = next.filter(|id| !found.contains(id)) {
            let Some(kin) = self.kin.get(&id) else {
                break;
            };
            found.push(id);
            next = kin.base;
        }
        found
    }

    /// The last class of the project `class` inherits from: the one that
    /// names what it extends of the engine.
    pub fn root(&self, class: Qual) -> Option<&Kin<'a>> {
        self.kin.get(self.lineage(class).last()?)
    }

    /// The interfaces `class` has, by itself or by what it inherits.
    pub fn interfaces(&self, class: Qual) -> Vec<Qual> {
        let lineage = self.lineage(class).into_iter();
        let kin = lineage.filter_map(|step| self.kin.get(&step));
        let mut held: Vec<Qual> = kin.flat_map(|kin| kin.implements.iter().copied()).collect();
        held.sort_unstable();
        held.dedup();
        held
    }

    fn is_interface(&self, class: Qual) -> bool {
        let kin = self.kin.get(&class);
        kin.is_some_and(|kin| kin.declared.sort == ClassSort::Interface)
    }

    /// The name of `method`, without its class.
    fn name(&self, method: Qual) -> Option<&'a str> {
        let held = self.methods.get(&method)?;
        let authoring = held.doc.authoring;
        Some(unqualified(authoring.name(held.declared.graph)?))
    }

    pub fn base(&self, class: Qual) -> Option<Qual> {
        self.kin.get(&class)?.base
    }

    /// The classes an instance of `class` may be of.
    pub fn among(&self, class: Qual) -> &[Qual] {
        self.among.get(&class).map_or(&[][..], |held| held)
    }

    /// The method the project declares first of those `method` replaces in
    /// turn, and what the engine calls it, when the engine has it.
    fn slot(&self, method: Qual) -> Slot<'a> {
        let mut at = method;
        for _ in 0..=self.methods.len() {
            let Some(next) = self.methods.get(&at).and_then(|held| held.over) else {
                break;
            };
            at = next;
        }
        let name = self
            .hook(at)
            .map(|(doc, id)| doc.symbols().native_member(id));
        let name = name.flatten().map(|(_, member)| &*member.name);
        (at, name)
    }

    /// The method of the engine that `method` implements by itself.
    fn hook(&self, method: Qual) -> Option<(Doc<'a>, SymbolId)> {
        let held = self.methods.get(&method)?;
        let over = held.declared.overrides.filter(|_| held.over.is_none())?;
        Some((held.doc, over))
    }

    /// The method of the engine that `method` implements, whichever of those
    /// it replaces says so.
    pub fn implements(&self, method: Qual) -> Option<(Doc<'a>, SymbolId)> {
        self.hook(self.slot(method).0)
    }

    /// Whether a script may run its own function in the place of `method`, as
    /// the one it replaces first says.
    pub fn is_scripted(&self, method: Qual) -> bool {
        let first = self.methods.get(&self.slot(method).0);
        first.is_some_and(|held| held.declared.dispatch == Dispatch::Scripts)
    }

    /// How others may ask an instance of `class` for `method`, as the one it
    /// replaces first says, and the function that lets them.
    pub fn remote(&self, class: Qual, method: Qual) -> Option<(Remote, Option<Qual>)> {
        let first = self.methods.get(&self.slot(method).0)?;
        let remote = first.declared.remote?;
        let check = remote
            .check
            .map(|id| self.runs(class, first.doc.member(id)));
        Some((remote, check))
    }

    /// The method `class` runs where `method` is asked for.
    pub fn runs(&self, class: Qual, method: Qual) -> Qual {
        let stated = self.methods.get(&method);
        if stated.is_some_and(|held| self.is_interface(held.class)) {
            let name = self.name(method);
            let steps = self.lineage(class).into_iter();
            let mut own = steps.flat_map(|step| self.own.get(&step).into_iter().flatten());
            return match own.find(|id| self.name(**id) == name) {
                Some(found) => *found,
                None => method,
            };
        }
        let wanted = self.slot(method);
        for step in self.lineage(class) {
            for id in self.own.get(&step).into_iter().flatten() {
                let (first, name) = self.slot(*id);
                if first == wanted.0 || (name.is_some() && name == wanted.1) {
                    return *id;
                }
            }
        }
        method
    }
}
