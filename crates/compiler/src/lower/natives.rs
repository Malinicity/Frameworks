//! The engine classes and enumerations the documents of a compilation name,
//! each of them once.

use super::doc::Doc;
use crate::input::Input;
use crate::ir::{Case, Enumeration, Qual, Signal, SignalId};
use crate::native::{Act, ENGINE, Native, NativeClass, Slot};
use crate::origin::{Origin, Sites, number};
use crate::refusal::{Reason, Refusal, Unsupported};
use std::collections::BTreeMap;
use visual::authoring::Authoring;
use visual::graph::{DataType, Pin, SymbolId};
use visual::semantic::{
    Native as Declared, NativeMember, NativeSort, Passing, Purity, Receiver, Route, Shape,
    TakenPort,
};

/// A declaration as the document that holds its record names it.
type Own = (u128, SymbolId);

#[derive(Default)]
pub(super) struct Natives {
    pub classes: Vec<NativeClass>,
    pub enumerations: Vec<Enumeration>,
    declared: BTreeMap<Own, Qual>,
    cases: BTreeMap<Own, SymbolId>,
    signals: BTreeMap<Own, SignalId>,
}

fn engine(at: usize) -> Qual {
    Qual {
        document: ENGINE,
        id: SymbolId::new(number(at)),
    }
}

impl Natives {
    /// Every record of the documents of `input`, joined by name.
    pub fn of(input: &Input<'_>, sites: &mut Sites) -> Result<Self, Refusal> {
        let mut all = Self::default();
        for authoring in input.documents() {
            all.enumerations_of(authoring, sites)?;
            for native in &authoring.symbols().natives {
                all.class((input, authoring), native)?;
            }
        }
        // The parameters of a signal may name any class or enumeration.
        for authoring in input.documents() {
            let found = all.signals_of(&Doc::new(authoring, &all))?;
            for (own, place, signal) in found {
                let mut classes = all.classes.iter_mut();
                if let Some(class) = classes.find(|class| class.id == place.owner)
                    && !class.signals.iter().any(|held| held.id == signal.id)
                {
                    class.signals.push(signal);
                }
                all.signals.insert(own, place);
            }
        }
        Ok(all)
    }

    fn enumerations_of(&mut self, authoring: &Authoring, sites: &mut Sites) -> Result<(), Refusal> {
        let document = authoring.id().number();
        let native = authoring.symbols().enumerations.iter();
        for theirs in native.filter(|held| held.source.is_engine()) {
            let known = self.enumerations.iter();
            let place = known
                .enumerate()
                .find(|(_, held)| *held.name == *theirs.name);
            let place = if let Some((at, _)) = place {
                at
            } else {
                let origin = Origin::declaration(authoring.id(), theirs.id);
                self.enumerations.push(Enumeration {
                    id: engine(self.enumerations.len()),
                    name: String::from(&*theirs.name),
                    cases: Vec::new(),
                    site: sites.intern(origin),
                });
                self.enumerations.len() - 1
            };
            let Some(held) = self.enumerations.get_mut(place) else {
                return Err(Refusal::internal("a native enumeration that was not kept"));
            };
            self.declared.insert((document, theirs.id), held.id);
            for case in &theirs.cases {
                let mut known = held.cases.iter();
                let same = known.find(|known| *known.name == *case.name);
                let id = match same {
                    Some(same) if same.discriminant == case.discriminant => same.id,
                    // Two documents took it from engines that disagree.
                    Some(_) => {
                        let origin = Origin::declaration(authoring.id(), theirs.id);
                        return Err(Refusal::at(Reason::StaleInterface, origin));
                    }
                    None => {
                        let id = SymbolId::new(number(held.cases.len()));
                        held.cases.push(Case {
                            id,
                            name: String::from(&*case.name),
                            discriminant: case.discriminant,
                        });
                        id
                    }
                };
                self.cases.insert((document, case.id), id);
            }
        }
        Ok(())
    }

    fn class(
        &mut self,
        (input, authoring): (&Input<'_>, &Authoring),
        theirs: &Declared,
    ) -> Result<(), Refusal> {
        let same = |held: &&NativeClass| *held.name == *theirs.name && held.sort == theirs.sort;
        let id = match self.classes.iter().find(same) {
            Some(held) if held.holding == theirs.holding => held.id,
            Some(_) => {
                let origin = Origin::declaration(authoring.id(), theirs.id);
                return Err(Refusal::at(Reason::StaleInterface, origin));
            }
            None => {
                let id = engine(self.classes.len());
                let lineage = theirs.lineage.iter();
                self.classes.push(NativeClass {
                    id,
                    name: String::from(&*theirs.name),
                    editor: input.is_of_editor(&theirs.name),
                    sort: theirs.sort.clone(),
                    holding: theirs.holding,
                    lineage: lineage.map(|name| String::from(&**name)).collect(),
                    signals: Vec::new(),
                });
                id
            }
        };
        let document = authoring.id().number();
        self.declared.insert((document, theirs.id), id);
        Ok(())
    }

    fn signals_of(&self, doc: &Doc<'_>) -> Result<Vec<(Own, SignalId, Signal)>, Refusal> {
        let mut found: Vec<(Own, SignalId, Signal)> = Vec::new();
        for native in &doc.symbols().natives {
            let Some(owner) = self.declared.get(&(doc.key, native.id)).copied() else {
                return Err(Refusal::internal("a native class that was not kept"));
            };
            for member in &native.members {
                let Shape::Signal { parameters } = &member.shape else {
                    continue;
                };
                let held = self.classes.iter().find(|class| class.id == owner);
                let held = held.map_or(&[][..], |class| &class.signals);
                let fresh = found.iter().filter(|(_, place, _)| place.owner == owner);
                let known = held
                    .iter()
                    .find(|signal| *signal.name == *member.name)
                    .map(|signal| signal.id);
                let id = if let Some(known) = known {
                    known
                } else {
                    Qual {
                        document: owner.document,
                        id: SymbolId::new(number(held.len() + fresh.count())),
                    }
                };
                let ports = parameters.iter().map(|taken| {
                    let name = String::from(&*taken.port.name);
                    (name, doc.ty(taken.port.ty()))
                });
                let signal = Signal {
                    id,
                    name: String::from(&*member.name),
                    params: ports.collect(),
                };
                found.push(((doc.key, member.id), SignalId { owner, id }, signal));
            }
        }
        Ok(found)
    }

    pub fn declaration(&self, own: Own) -> Option<Qual> {
        self.declared.get(&own).copied()
    }

    pub fn case(&self, own: Own) -> Option<SymbolId> {
        self.cases.get(&own).copied()
    }

    pub fn signal(&self, own: Own) -> Option<SignalId> {
        self.signals.get(&own).copied()
    }
}

fn slot(doc: &Doc<'_>, taken: &TakenPort) -> Slot {
    Slot {
        name: String::from(&*taken.port.name),
        ty: doc.ty(taken.port.ty()),
        passing: taken.passing,
        optional: taken.optional,
        pin: Pin::Port(taken.port.id),
    }
}

/// What a node does with the native member it names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Doing {
    Call,
    Read,
    Write,
}

impl Doc<'_> {
    /// How `member` is used, as a program states it.
    pub(super) fn native(
        &self,
        (declared, member): (&Declared, &NativeMember),
        doing: Doing,
    ) -> Result<Native, Refusal> {
        let id = self.natives.declaration((self.key, declared.id));
        let owner = id.ok_or(Refusal::internal("a native class that was not kept"))?;
        let value = |ty: DataType, passing: Passing| Slot {
            name: String::from(&*member.name),
            ty: self.ty(ty),
            passing,
            optional: false,
            pin: Pin::Value,
        };
        let (act, args, result, reads) = match (doing, &member.route, &member.shape) {
            (
                Doing::Call,
                Route::Method {
                    receiver, dynamic, ..
                },
                Shape::Function {
                    purity,
                    inputs,
                    outputs,
                },
            ) => {
                // A function of a script takes what it declares, and one of
                // no instance needs the script it is written in.
                if let NativeSort::Script { path, .. } = &declared.sort
                    && (*dynamic || (*receiver == Receiver::Static && path.is_empty()))
                {
                    let origin = Origin::declaration(self.authoring.id(), member.id);
                    let why = Reason::Unsupported(Unsupported::NativeUse);
                    return Err(Refusal::at(why, origin));
                }
                let act = if matches!(declared.sort, NativeSort::Script { .. }) {
                    Act::Invoke {
                        receiver: *receiver,
                    }
                } else {
                    Act::Call {
                        receiver: *receiver,
                        dynamic: *dynamic,
                    }
                };
                let args = inputs.iter().map(|taken| slot(self, taken)).collect();
                let result = outputs.first().map(|taken| slot(self, taken));
                (act, args, result, *purity == Purity::Pure)
            }
            (
                Doing::Call,
                Route::Stated,
                Shape::Function {
                    inputs, outputs, ..
                },
            ) => {
                let args: Vec<Slot> = inputs.iter().map(|taken| slot(self, taken)).collect();
                let result = outputs.first().map(|taken| slot(self, taken));
                let mut held = args.iter().chain(&result);
                if !held.all(|slot| crate::emit::crosses(&slot.ty)) {
                    let origin = Origin::declaration(self.authoring.id(), member.id);
                    let why = Reason::Unsupported(Unsupported::NativeUse);
                    return Err(Refusal::at(why, origin));
                }
                let act = Act::Invoke {
                    receiver: Receiver::Instance,
                };
                (act, args, result, false)
            }
            (
                Doing::Read,
                Route::Property {
                    getter,
                    index,
                    passing,
                    ..
                },
                Shape::Variable { default, .. },
            ) => {
                let act = Act::Read {
                    getter: String::from(&**getter),
                    index: *index,
                };
                let result = value(default.data_type(), *passing);
                (act, Vec::new(), Some(result), true)
            }
            (
                Doing::Write,
                Route::Property {
                    getter,
                    setter,
                    index,
                    passing,
                    ..
                },
                Shape::Variable { default, .. },
            ) => {
                // A property that is read by its name is written by its name.
                let through = if getter.is_empty() { getter } else { setter };
                let act = Act::Write {
                    setter: String::from(&**through),
                    index: *index,
                };
                let args = Vec::from([value(default.data_type(), *passing)]);
                (act, args, None, false)
            }
            _ => {
                let origin = Origin::declaration(self.authoring.id(), member.id);
                let why = Reason::Unsupported(Unsupported::NativeUse);
                return Err(Refusal::at(why, origin));
            }
        };
        Ok(Native {
            owner,
            name: String::from(&*member.name),
            act,
            args,
            result,
            reads,
        })
    }
}
