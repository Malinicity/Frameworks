//! Static resolution of the nodes that refer to declarations and types: what
//! ports they present, and from which graphs they may be used.

mod collections;
mod contents;
mod flow;
mod gather;
mod refer;
mod service;
mod signals;
mod values;

pub(super) use contents::given;
pub use contents::{Command, FINISHED, FOUND, UPDATED};
pub use signals::{SOURCE_LOST, TIMED_OUT};

use super::{Carries, Content, Function, Port, Scope, Symbols, Tunnel};
use crate::document::GraphId;
use crate::graph::{
    Contract, DataType, GraphError, Kind, Pin, PinSpec, Refer, SymbolId, ValueType,
};
use std::sync::Arc;

fn execution(pin: Pin) -> PinSpec {
    PinSpec::named(pin, ValueType::Execution, pin.label())
}

fn data(pin: Pin, ty: DataType) -> PinSpec {
    PinSpec::named(pin, ty.value(), pin.label())
}

fn pins(lead: Option<Pin>, ports: &[Port]) -> Vec<PinSpec> {
    let mut pins = Vec::new();
    pins.extend(lead.map(execution));
    pins.extend(
        ports
            .iter()
            .map(|port| PinSpec::named(Pin::Port(port.id), port.ty().value(), &port.name)),
    );
    pins
}

fn tunnels(tunnels: &[Tunnel]) -> Vec<PinSpec> {
    let pin = |tunnel: &Tunnel| {
        let ty = match &tunnel.carries {
            Carries::Execution => ValueType::Execution,
            Carries::Data(value) => value.data_type().value(),
        };
        PinSpec::named(Pin::Port(tunnel.id), ty, &tunnel.name)
    };
    tunnels.iter().map(pin).collect()
}

/// `inputs` followed by the pin that names the object, when there is one.
pub(super) fn addressed(mut inputs: Vec<PinSpec>, target: Option<PinSpec>) -> Vec<PinSpec> {
    inputs.extend(target);
    inputs
}

fn title(verb: &str, name: &str) -> String {
    let mut title = String::from(verb);
    title.push_str(name);
    title
}

impl Symbols {
    /// The contract of a node of `kind`, or `None` if it refers to something
    /// not declared here. Catalog kinds resolve to `None` as well: their
    /// contract is the catalog's.
    pub fn contract<'a>(
        &self,
        kind: Kind,
        graph_name: impl Fn(GraphId) -> Option<&'a str>,
    ) -> Option<Arc<Contract>> {
        if let Some(contract) = self.taken_contract(kind) {
            return Some(Arc::new(contract));
        }
        let named = |function: &Function| graph_name(function.graph);
        if let Kind::Unknown(id) = kind {
            let word = self.unknown.word(id)?;
            return Some(Arc::new(Contract::resolved(word, Vec::new(), Vec::new())));
        }
        let contract = match kind {
            Kind::Get(id) => {
                let variable = self.variable(id)?;
                let value = PinSpec::named(Pin::Value, variable.ty().value(), &variable.name);
                Contract::resolved(
                    &title("Get ", &variable.name),
                    self.target_pin(kind).into_iter().collect(),
                    Vec::from([value]),
                )
            }
            Kind::Set(id) => {
                let variable = self.variable(id)?;
                let value = PinSpec::named(Pin::Value, variable.ty().value(), &variable.name);
                Contract::resolved(
                    &title("Set ", &variable.name),
                    addressed(
                        Vec::from([execution(Pin::Enter), value]),
                        self.target_pin(kind),
                    ),
                    Vec::from([execution(Pin::Next)]),
                )
            }
            Kind::Call(id) => {
                let function = self.function(id)?;
                let (enter, next) = function.purity.call_pins();
                Contract::resolved(
                    &title(function.purity.verb(), named(function)?),
                    addressed(pins(enter, &function.inputs), self.target_pin(kind)),
                    pins(next, &function.outputs),
                )
            }
            Kind::Parent(id) => {
                let function = self.function(id)?;
                let (enter, next) = function.purity.call_pins();
                Contract::resolved(
                    &title("Parent: ", named(function)?),
                    pins(enter, &function.inputs),
                    pins(next, &function.outputs),
                )
            }
            Kind::Entry(id) => {
                let function = self.function(id)?;
                Contract::resolved(
                    named(function)?,
                    Vec::new(),
                    pins(Some(Pin::Next), &function.inputs),
                )
            }
            Kind::Return(id) => {
                let function = self.function(id)?;
                Contract::resolved(
                    &title("Return from ", named(function)?),
                    pins(Some(Pin::Enter), &function.outputs),
                    Vec::new(),
                )
            }
            Kind::Emit(id) => {
                let signal = self.signal(id)?;
                Contract::resolved(
                    &title("Emit ", &signal.name),
                    addressed(
                        pins(Some(Pin::Enter), &signal.parameters),
                        self.target_pin(kind),
                    ),
                    Vec::from([execution(Pin::Next)]),
                )
            }
            Kind::Handler(id) => {
                let signal = self.signal(id)?;
                Contract::resolved(
                    &title("On ", &signal.name),
                    Vec::new(),
                    pins(Some(Pin::Next), &signal.parameters),
                )
            }
            Kind::Await(id) => self.await_contract(id)?,
            Kind::Listen(link) => self.listen_contract(link, graph_name)?,
            Kind::Gather(gather, id) => self.gather_contract(gather, id, graph_name)?,
            Kind::Reference(id) => self.reference_contract(id, graph_name)?,
            Kind::Send(to, id) => self.send_contract(to, id, graph_name)?,
            Kind::Several(several) => self.several_contract(several)?,
            Kind::Expand(id) => {
                let item = self.expansion(id)?;
                Contract::resolved(
                    graph_name(item.graph)?,
                    tunnels(&item.inputs),
                    tunnels(&item.outputs),
                )
            }
            Kind::Inputs(id) => {
                let item = self.expansion(id)?;
                Contract::resolved("Inputs", Vec::new(), tunnels(&item.inputs))
            }
            Kind::Outputs(id) => {
                let item = self.expansion(id)?;
                Contract::resolved("Outputs", tunnels(&item.outputs), Vec::new())
            }
            other => return self.type_contract(other).map(Arc::new),
        };
        Some(Arc::new(contract))
    }

    fn type_contract(&self, kind: Kind) -> Option<Contract> {
        let contract = match kind {
            Kind::Make(id) => {
                let structure = self.structure(id)?;
                Contract::resolved(
                    &title("Make ", &structure.name),
                    pins(None, &structure.fields),
                    Vec::from([data(Pin::Value, DataType::Struct(id))]),
                )
            }
            Kind::Break(id) => {
                let structure = self.structure(id)?;
                Contract::resolved(
                    &title("Break ", &structure.name),
                    Vec::from([data(Pin::Value, DataType::Struct(id))]),
                    pins(None, &structure.fields),
                )
            }
            Kind::Field(id) => {
                let (structure, field) = self.field(id)?;
                let mut name = title("Get ", &structure.name);
                name.push('.');
                name.push_str(&field.name);
                let result = PinSpec::named(Pin::Result, field.ty().value(), &field.name);
                Contract::resolved(
                    &name,
                    Vec::from([data(Pin::Value, DataType::Struct(structure.id))]),
                    Vec::from([result]),
                )
            }
            Kind::With(id) => {
                let (structure, field) = self.field(id)?;
                let mut name = title("With ", &structure.name);
                name.push('.');
                name.push_str(&field.name);
                let whole = DataType::Struct(structure.id);
                Contract::resolved(
                    &name,
                    Vec::from([
                        data(Pin::Value, whole),
                        PinSpec::named(Pin::Port(id), field.ty().value(), &field.name),
                    ]),
                    Vec::from([data(Pin::Result, whole)]),
                )
            }
            Kind::Switch(id) => {
                let enumeration = self.enumeration(id)?;
                let cases = enumeration.cases.iter().map(|case| {
                    PinSpec::named(Pin::Port(case.id), ValueType::Execution, &case.name)
                });
                Contract::resolved(
                    &title("Switch on ", &enumeration.name),
                    Vec::from([execution(Pin::Enter), data(Pin::Value, DataType::Enum(id))]),
                    cases.collect(),
                )
            }
            Kind::Equal(id) => {
                let enumeration = self.enumeration(id)?;
                let ty = DataType::Enum(id);
                Contract::resolved(
                    &title("Equal ", &enumeration.name),
                    Vec::from([data(Pin::Left, ty), data(Pin::Right, ty)]),
                    Vec::from([data(Pin::Result, DataType::Boolean)]),
                )
            }
            Kind::Literal(ty) if !ty.is_primitive() && self.declares_type(ty) => {
                let mut name = self.type_name(ty);
                name.push_str(" literal");
                Contract::resolved(&name, Vec::new(), Vec::from([data(Pin::Value, ty)]))
            }
            Kind::Relay(Some(ty)) if !ty.is_primitive() && self.declares_type(ty) => {
                Contract::resolved(
                    "Reroute",
                    Vec::from([data(Pin::In, ty)]),
                    Vec::from([data(Pin::Out, ty)]),
                )
            }
            Kind::Collection(operation, ty) if operation.admits(ty) && self.declares_type(ty) => {
                self.collection_contract(operation, ty)?
            }
            Kind::Row(_) | Kind::Rows(_) | Kind::Timeline(_) => self.content_contract(kind)?,
            other => return self.value_contract(other),
        };
        Some(contract)
    }

    /// Whether a node of `kind` may be placed in `graph`.
    pub fn visible(&self, kind: Kind, graph: GraphId) -> Result<(), GraphError> {
        let member = |id: SymbolId| {
            if self.accessible(id, graph) {
                Ok(())
            } else {
                Err(GraphError::Inaccessible)
            }
        };
        let body = |id: SymbolId| {
            let function = self.function(id).ok_or(GraphError::Unresolved)?;
            if function.graph == graph {
                Ok(())
            } else {
                Err(GraphError::OutOfScope)
            }
        };
        let declared = |found: bool| {
            if found {
                Ok(())
            } else {
                Err(GraphError::Unresolved)
            }
        };
        match kind {
            Kind::Get(id) | Kind::Set(id) => {
                let Some(variable) = self.variable(id) else {
                    declared(self.variable_type(id).is_some())?;
                    return member(id);
                };
                match variable.scope {
                    Scope::Member => Ok(()),
                    Scope::Class(_) => member(id),
                    Scope::Local(owner) => {
                        let function = self.function(owner).ok_or(GraphError::Unresolved)?;
                        if function.graph == self.home(graph) {
                            Ok(())
                        } else {
                            Err(GraphError::OutOfScope)
                        }
                    }
                }
            }
            Kind::Call(id) => {
                declared(self.function(id).is_some() || self.takes(kind))?;
                let own = self.function(id).filter(|_| self.waits(id));
                let own = own.and_then(Function::runs_for);
                if own.is_some_and(|class| !self.runs_as(class, graph)) {
                    return Err(GraphError::OutOfScope);
                }
                member(id)
            }
            Kind::Parent(id) => {
                declared(self.function(id).is_some() || self.takes(kind))?;
                let own = self.function_of(self.home(graph));
                if own.is_some_and(|own| own.overrides == Some(id)) {
                    Ok(())
                } else {
                    Err(GraphError::OutOfScope)
                }
            }
            Kind::Service(service, of) => self.admits_service(service, of, graph),
            Kind::Row(_) | Kind::Rows(_) => declared(self.content_contract(kind).is_some()),
            Kind::Timeline(id) => {
                let owner = self.content(id).and_then(Content::owner);
                if self.runs_as(owner.ok_or(GraphError::Unresolved)?, graph) {
                    Ok(())
                } else {
                    Err(GraphError::OutOfScope)
                }
            }
            Kind::Refer(refer) => {
                declared(self.refer_contract(refer).is_some())?;
                match refer {
                    Refer::Itself(class) if !self.runs_as(class, graph) => {
                        Err(GraphError::OutOfScope)
                    }
                    _ => Ok(()),
                }
            }
            Kind::Emit(id) | Kind::Handler(id) => {
                declared(self.signal(id).is_some() || self.takes(kind))?;
                member(id)
            }
            Kind::Await(id) => {
                declared(self.await_contract(id).is_some())?;
                member(id)
            }
            Kind::Listen(link) => {
                declared(self.signal(link.signal).is_some() || self.shape(link.signal).is_some())?;
                member(link.signal)?;
                declared(link.method.is_none_or(|id| !self.waits(id)))?;
                link.method.map_or(Ok(()), member)
            }
            Kind::Gather(_, id) | Kind::Reference(id) => {
                declared(self.purity(id).is_some() && !self.waits(id))?;
                member(id)
            }
            Kind::Send(_, id) => {
                declared(self.is_remote(id))?;
                member(id)
            }
            Kind::Several(several) => declared(self.several_contract(several).is_some()),
            Kind::Entry(id) | Kind::Return(id) => body(id),
            Kind::Inputs(id) | Kind::Outputs(id) => {
                let item = self.expansion(id).ok_or(GraphError::Unresolved)?;
                if item.graph == graph {
                    Ok(())
                } else {
                    Err(GraphError::OutOfScope)
                }
            }
            Kind::Expand(id) => {
                let item = self.expansion(id).ok_or(GraphError::Unresolved)?;
                match item.parent {
                    Some(parent) if parent != graph => Err(GraphError::OutOfScope),
                    _ => Ok(()),
                }
            }
            Kind::Make(id) | Kind::Break(id) => declared(self.structure(id).is_some()),
            Kind::Field(id) | Kind::With(id) => declared(self.field(id).is_some()),
            Kind::Switch(id) | Kind::Equal(id) => declared(self.enumeration(id).is_some()),
            Kind::Literal(ty) | Kind::Relay(Some(ty)) | Kind::Select(ty) | Kind::Same(ty) => {
                declared(self.declares_type(ty))
            }
            Kind::Operate(operator, of) => declared(operator.admits(of)),
            Kind::Flow(flow) => {
                declared(flow.is_valid() && kind.typed().is_none_or(|ty| self.declares_type(ty)))
            }
            Kind::Compose(of) | Kind::Decompose(of) => declared(!of.components().is_empty()),
            Kind::Collection(operation, ty) => {
                declared(operation.admits(ty) && self.declares_type(ty))
            }
            _ => Ok(()),
        }
    }
}
