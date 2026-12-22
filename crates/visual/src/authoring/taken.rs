//! Keeping what a document uses of the engine: taking a member the first time
//! it is used, and taking it again after the engine or a script changed it.
//!
//! A member keeps its identity and those of its ports by name, so its nodes
//! stay connected wherever the new signature still admits them.

use super::StructureError;
use super::plan::Draft;
use crate::catalog::{Card, Domain, Form, Offer, Parameter, Slot, Type};
use crate::graph::{DataType, Literal, SymbolId};
use crate::semantic::{
    Access, Case, Enumeration, Native, NativeMember, Port, Purity, Route, Shape, Source, TakenPort,
};

/// The name of the output that carries what a function gives.
const RESULT: &str = "result";

/// Whether the two agree on what changes nothing, which the revision does not say.
pub(super) fn same_effects(form: &Form, shape: &Shape) -> bool {
    let (Form::Method { reads, output, .. }, Shape::Function { purity, .. }) = (form, shape) else {
        return true;
    };
    (*purity == Purity::Pure) == (*reads && output.is_some())
}

pub(super) const fn same_form(form: &Form, shape: &Shape) -> bool {
    matches!(
        (form, shape),
        (Form::Method { .. }, Shape::Function { .. })
            | (Form::Property { .. }, Shape::Variable { .. })
            | (Form::Signal { .. }, Shape::Signal { .. })
            | (Form::Constant(_), Shape::Constant(_))
    )
}

impl Draft {
    /// The record of `card`, made if there is none.
    fn keep(&mut self, card: &Card) -> Result<SymbolId, StructureError> {
        let same = |held: &&mut Native| held.name == card.name && held.sort == card.sort;
        if let Some(held) = self.symbols.natives.iter_mut().find(same) {
            held.lineage.clone_from(&card.lineage);
            held.required.clone_from(&card.required);
            held.holding = card.holding;
            return Ok(held.id);
        }
        let id = self.allocate()?;
        self.symbols.natives.push(Native {
            id,
            name: card.name.clone(),
            sort: card.sort.clone(),
            holding: card.holding,
            lineage: card.lineage.clone(),
            required: card.required.clone(),
            members: Vec::new(),
        });
        Ok(id)
    }

    /// State the class named as `card` the way `card` does, under the identity
    /// it has: what an author accepts by bringing it up to date.
    pub(super) fn restate(&mut self, card: &Card) {
        let named = |held: &&mut Native| held.name == card.name;
        if let Some(held) = self.symbols.natives.iter_mut().find(named) {
            held.sort.clone_from(&card.sort);
            held.holding = card.holding;
            held.lineage.clone_from(&card.lineage);
            held.required.clone_from(&card.required);
        }
    }

    /// The enumeration `domain`, with any case it did not have yet.
    fn keep_domain(&mut self, domain: &Domain) -> Result<SymbolId, StructureError> {
        let same = |held: &Enumeration| held.source.is_engine() && held.name == domain.name;
        let known = self.symbols.enumerations.iter().find(|held| same(held));
        let (id, held) = match known {
            Some(held) => (held.id, held.cases.clone()),
            None => (self.allocate()?, Vec::new()),
        };
        let mut cases = Vec::new();
        for (name, discriminant) in &domain.cases {
            let case = held.iter().find(|case| case.name == *name);
            cases.push(Case {
                id: match case {
                    Some(case) => case.id,
                    None => self.allocate()?,
                },
                name: name.clone(),
                discriminant: *discriminant,
            });
        }
        let mut enumerations = self.symbols.enumerations.iter_mut();
        match enumerations.find(|held| held.id == id) {
            Some(held) => held.cases = cases,
            None => self.symbols.enumerations.push(Enumeration {
                id,
                name: domain.name.clone(),
                next: 0,
                source: Source::Engine,
                cases,
            }),
        }
        Ok(id)
    }

    /// The identity of a name a signature mentions.
    fn mentioned(&self, ty: &Type) -> Option<SymbolId> {
        match ty {
            Type::Object(name) => {
                let mut natives = self.symbols.natives.iter();
                let class = |held: &&Native| {
                    held.name == *name && matches!(held.instance(), Some(DataType::Object(_)))
                };
                Some(natives.find(class)?.id)
            }
            Type::Enumeration(name) => {
                let mut held = self.symbols.enumerations.iter();
                Some(
                    held.find(|held| held.source.is_engine() && held.name == *name)?
                        .id,
                )
            }
            _ => None,
        }
    }

    fn port(
        &mut self,
        name: &str,
        slot: &Slot,
        engine: Option<&crate::catalog::Default>,
        (open, known): (DataType, Option<&TakenPort>),
    ) -> Result<TakenPort, StructureError> {
        let ty = slot.ty.stated(open, &|ty| self.mentioned(ty));
        let ty = ty.ok_or(StructureError::Unavailable)?;
        // What the engine does not type keeps what its author said.
        let said = known.filter(|_| slot.ty.is_open());
        let default = match (said, engine) {
            (Some(known), _) => known.port.default.clone(),
            (None, Some(engine)) => self.engine_default(ty, engine),
            (None, None) => Literal::default_of(ty),
        };
        let id = match known {
            Some(known) => known.port.id,
            None => self.allocate()?,
        };
        Ok(TakenPort {
            origin: id,
            port: Port {
                id,
                name: name.into(),
                default,
            },
            passing: slot.passing,
            optional: engine.is_some(),
        })
    }

    /// What the engine uses for a port of type `ty`, as far as a document can
    /// state it. It is shown; the engine's own value is what runs.
    fn engine_default(&self, ty: DataType, engine: &crate::catalog::Default) -> Literal {
        let case = |of: SymbolId| {
            let number: i64 = engine.text.parse().ok()?;
            let mut cases = self.symbols.enumeration(of)?.cases.iter();
            let case = cases.find(|case| case.discriminant == number)?.id;
            Some(Literal::Case { of, case })
        };
        let stated = match ty {
            DataType::Enum(of) => case(of),
            DataType::Object(of) => Some(Literal::Null(of)),
            _ => engine.value.clone().filter(|held| held.data_type() == ty),
        };
        match stated {
            Some(stated) => stated,
            None => Literal::default_of(ty),
        }
    }

    fn ports(
        &mut self,
        ports: &[Parameter],
        open: DataType,
        known: &[TakenPort],
    ) -> Result<Vec<TakenPort>, StructureError> {
        let mut taken = Vec::new();
        for port in ports {
            let held = known.iter().find(|held| held.port.name == port.name);
            let context = (open, held);
            taken.push(self.port(&port.name, &port.slot, port.default.as_ref(), context)?);
        }
        Ok(taken)
    }

    /// The shape of `form`, keeping the identities of the ports of `known`
    /// that are still there.
    fn shape(
        &mut self,
        form: &Form,
        open: DataType,
        known: Option<&Shape>,
    ) -> Result<(Route, Shape), StructureError> {
        let (held_in, held_out): (&[TakenPort], &[TakenPort]) = match known {
            Some(Shape::Function {
                inputs, outputs, ..
            }) => (inputs, outputs),
            Some(Shape::Signal { parameters }) => (parameters, &[]),
            _ => (&[], &[]),
        };
        Ok(match form {
            Form::Method {
                receiver,
                overridable,
                dynamic,
                reads,
                inputs,
                output,
            } => {
                let inputs = self.ports(inputs, open, held_in)?;
                let outputs = match output {
                    Some(slot) => {
                        Vec::from([self.port(RESULT, slot, None, (open, held_out.first()))?])
                    }
                    None => Vec::new(),
                };
                let pure = *reads && !outputs.is_empty();
                (
                    Route::Method {
                        receiver: *receiver,
                        overridable: *overridable,
                        dynamic: *dynamic,
                    },
                    Shape::Function {
                        purity: if pure { Purity::Pure } else { Purity::Impure },
                        inputs,
                        outputs,
                    },
                )
            }
            Form::Property {
                getter,
                setter,
                index,
                slot,
            } => {
                let ty = slot.ty.stated(open, &|ty| self.mentioned(ty));
                let ty = ty.ok_or(StructureError::Unavailable)?;
                let said = known.and_then(Shape::value).filter(|_| slot.ty.is_open());
                (
                    Route::Property {
                        getter: getter.clone(),
                        setter: setter.clone(),
                        index: *index,
                        passing: slot.passing,
                    },
                    Shape::Variable {
                        default: match said {
                            Some(said) => said.clone(),
                            None => Literal::default_of(ty),
                        },
                        access: if setter.is_empty() {
                            Access::ReadOnly
                        } else {
                            Access::ReadWrite
                        },
                    },
                )
            }
            Form::Signal { parameters } => (
                Route::Name,
                Shape::Signal {
                    parameters: self.ports(parameters, open, held_in)?,
                },
            ),
            Form::Constant(value) => (Route::Name, Shape::Constant(value.clone())),
        })
    }

    /// Keep what `offer` offers and give the identity of the member, or of
    /// the owner when it offers no member.
    pub(super) fn take(&mut self, offer: &Offer) -> Result<SymbolId, StructureError> {
        let owner = self.keep(&offer.owner)?;
        let Some((name, revision, form)) = &offer.member else {
            return Ok(owner);
        };
        for class in &offer.classes {
            self.keep(class)?;
        }
        for domain in &offer.domains {
            self.keep_domain(domain)?;
        }
        let known = self.symbols.native(owner).and_then(|native| {
            let mut members = native.members.iter();
            let same = |held: &&NativeMember| {
                held.name == *name && held.route != Route::Stated && same_form(form, &held.shape)
            };
            members.find(same).cloned()
        });
        if let Some(known) = &known
            && known.revision == *revision
            && same_effects(form, &known.shape)
        {
            return Ok(known.id);
        }
        let held = known.as_ref().map(|known| &known.shape);
        let (route, shape) = self.shape(form, offer.open, held)?;
        let id = match &known {
            Some(known) => known.id,
            None => self.allocate()?,
        };
        let member = NativeMember {
            id,
            name: name.clone(),
            revision: *revision,
            route,
            shape,
        };
        let mut natives = self.symbols.natives.iter_mut();
        let native = natives.find(|native| native.id == owner);
        let members = &mut native.ok_or(StructureError::MissingSymbol)?.members;
        match members.iter_mut().find(|held| held.id == id) {
            Some(held) => *held = member,
            None => members.push(member),
        }
        Ok(id)
    }
}
