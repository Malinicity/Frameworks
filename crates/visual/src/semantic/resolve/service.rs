//! The contracts of the nodes that do a frequent job of a game.

use super::{execution, title};
use crate::document::GraphId;
use crate::graph::{
    AbilityNode, AbilityPart, AbilityShape, About, Carried, Contract, DataType, Element,
    GraphError, Part, Pin, PinSpec, Service, SymbolId, ValueType,
};
use crate::semantic::{ClassSort, NativeSort, Symbols};

const FAILED: &str = "Failed";

impl Service {
    /// Whether it exists with a class, or without one.
    pub(crate) const fn takes_class(self, given: bool) -> bool {
        match self.about() {
            About::Nothing => !given,
            About::Class(_) | About::Among(_) | About::Made | About::Structure => given,
            About::Perhaps(_) => true,
        }
    }
}

impl Symbols {
    /// Whether the node exists for `of`, as far as the document knows it.
    fn offers(&self, service: Service, of: Option<SymbolId>) -> bool {
        let one;
        let wanted: &[&str] = match service.about() {
            About::Nothing => return of.is_none(),
            About::Class(wanted) => {
                one = [wanted];
                &one
            }
            About::Among(wanted) => wanted,
            About::Structure => return of.is_some_and(|id| self.structure(id).is_some()),
            About::Made => return of.is_some_and(|class| self.is_made(class)),
            About::Perhaps(wanted) => {
                if of.is_none() {
                    return true;
                }
                one = [wanted];
                &one
            }
        };
        let is_one = |class| {
            let lineage = self.engine_lineage(class);
            self.is_class(class) && wanted.iter().any(|held| lineage.contains(held))
        };
        of.is_some_and(is_one)
    }

    /// Whether there are objects of the class and not only of its heirs. A
    /// class of another extension is one; whether the engine can instantiate
    /// it is asked when the node runs.
    fn is_made(&self, class: SymbolId) -> bool {
        let own = self.class(class);
        let own = own.is_none_or(|held| held.sort == ClassSort::Concrete);
        let native = self.native(class);
        let made = native.is_none_or(|held| match held.sort {
            NativeSort::Class => true,
            NativeSort::Script { .. } => !held.is_scripting(),
            NativeSort::Singleton | NativeSort::Builtin | NativeSort::Utility => false,
        });
        own && made && self.is_class(class)
    }

    /// The type of a part, or nothing for one that says what class a node
    /// without a class found.
    fn part_type(&self, (_, carried): Part, of: Option<SymbolId>) -> Option<DataType> {
        Some(match carried {
            Carried::Boolean => DataType::Boolean,
            Carried::Integer => DataType::Integer,
            Carried::Float => DataType::Float,
            Carried::Text => DataType::Text,
            Carried::Builtin(held) => DataType::Builtin(held),
            Carried::Object => DataType::Object(of?),
            Carried::Objects => DataType::List(Element::Object(of?)),
            Carried::Stored => DataType::Stored(of?),
            Carried::Record => DataType::Struct(of?),
        })
    }

    /// Whether `graph` is the body of a function of an ability.
    fn in_ability(&self, graph: GraphId) -> bool {
        let own = self.function_of(self.home(graph));
        let own = own.and_then(crate::semantic::Function::runs_for);
        own.and_then(|own| self.class(own))
            .is_some_and(|class| class.ability)
    }

    /// The pins of a node of an ability: events have no way in, reads have no
    /// execution at all.
    fn ability_contract(&self, node: AbilityNode) -> Contract {
        let data = |held: &'static [AbilityPart]| {
            let each = (0..).zip(held).filter_map(move |(at, part)| {
                let ty = self.part_type(*part, None)?;
                Some(PinSpec::named(Pin::Slot(at), ty.value(), part.0))
            });
            each.collect::<Vec<PinSpec>>()
        };
        let runs = matches!(node.shape(), AbilityShape::Action | AbilityShape::Wait);
        let mut inputs = if runs {
            Vec::from([execution(Pin::Enter)])
        } else {
            Vec::new()
        };
        inputs.extend(data(node.takes()));
        let ways = node.ways().iter().map(|(pin, name)| {
            if name.is_empty() {
                execution(*pin)
            } else {
                PinSpec::named(*pin, ValueType::Execution, name)
            }
        });
        let mut outputs: Vec<PinSpec> = ways.collect();
        outputs.extend(data(node.gives()));
        Contract::resolved(node.title(), inputs, outputs)
    }

    pub(super) fn service_contract(
        &self,
        service: Service,
        of: Option<SymbolId>,
    ) -> Option<Contract> {
        if !self.offers(service, of) {
            return None;
        }
        if let Service::Ability(node) = service {
            return Some(self.ability_contract(node));
        }
        let parts = |held: &'static [Part]| {
            let each = (0..).zip(held).filter_map(move |(at, part)| {
                let ty = self.part_type(*part, of)?;
                Some(PinSpec::named(Pin::Slot(at), ty.value(), part.0))
            });
            each.collect::<Vec<PinSpec>>()
        };
        let mut inputs = Vec::from([execution(Pin::Enter)]);
        inputs.extend(parts(service.takes()));
        let mut outputs = Vec::new();
        if let Some(body) = service.body() {
            outputs.push(PinSpec::named(Pin::Body, ValueType::Execution, body));
        }
        outputs.push(execution(service.done()));
        if service.misses() {
            outputs.push(PinSpec::named(Pin::False, ValueType::Execution, FAILED));
        }
        for (pin, name) in service.ways() {
            outputs.push(PinSpec::named(*pin, ValueType::Execution, name));
        }
        // What is given and what is taken are told apart by the side.
        outputs.extend(parts(service.gives()));
        let mut name = String::from(service.title());
        if let Some(of) = of {
            let held = self.structure(of).map(|held| &*held.name);
            name = title(&title(&name, " · "), held.or_else(|| self.class_name(of))?);
        }
        Some(Contract::resolved(&name, inputs, outputs))
    }

    /// Whether a node of `graph` can do this: the class is known, and the
    /// object that runs it is of the one the engine asks for.
    pub(super) fn admits_service(
        &self,
        service: Service,
        of: Option<SymbolId>,
        graph: GraphId,
    ) -> Result<(), GraphError> {
        if !self.offers(service, of) {
            return Err(GraphError::Unresolved);
        }
        if matches!(service, Service::Ability(_)) && !self.in_ability(graph) {
            return Err(GraphError::OutOfScope);
        }
        let Some(wanted) = service.runs_as() else {
            return Ok(());
        };
        let own = self.function_of(self.home(graph));
        let own = own.and_then(crate::semantic::Function::runs_for);
        if own.is_some_and(|own| self.engine_lineage(own).contains(&wanted)) {
            Ok(())
        } else {
            Err(GraphError::OutOfScope)
        }
    }
}
