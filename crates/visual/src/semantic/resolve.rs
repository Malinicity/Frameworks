//! Static resolution of the nodes that refer to declarations: what ports they
//! present, and from which graphs they may be used.

use super::{Function, Port, Scope, Symbols};
use crate::document::GraphId;
use crate::graph::{Contract, GraphError, Kind, Pin, PinSpec, SymbolId, ValueType};
use std::sync::Arc;

fn execution(pin: Pin) -> PinSpec {
    PinSpec::named(pin, ValueType::Execution, pin.label())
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

fn title(verb: &str, name: &str) -> String {
    let mut title = String::from(verb);
    title.push_str(name);
    title
}

impl Symbols {
    /// The contract of a node of `kind`, or `None` if it refers to nothing
    /// declared here. Kinds without a reference resolve to `None` as well:
    /// their contract is the catalog's.
    pub fn contract<'a>(
        &self,
        kind: Kind,
        graph_name: impl Fn(GraphId) -> Option<&'a str>,
    ) -> Option<Arc<Contract>> {
        let named = |function: &Function| graph_name(function.graph);
        let contract = match kind {
            Kind::Get(id) => {
                let variable = self.variable(id)?;
                let value = PinSpec::named(Pin::Value, variable.ty().value(), &variable.name);
                Contract::resolved(
                    &title("Get ", &variable.name),
                    Vec::new(),
                    Vec::from([value]),
                )
            }
            Kind::Set(id) => {
                let variable = self.variable(id)?;
                let value = PinSpec::named(Pin::Value, variable.ty().value(), &variable.name);
                Contract::resolved(
                    &title("Set ", &variable.name),
                    Vec::from([execution(Pin::Enter), value]),
                    Vec::from([execution(Pin::Next)]),
                )
            }
            Kind::Call(id) => {
                let function = self.function(id)?;
                Contract::resolved(
                    &title("Call ", named(function)?),
                    pins(Some(Pin::Enter), &function.inputs),
                    pins(Some(Pin::Next), &function.outputs),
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
            _ => return None,
        };
        Some(Arc::new(contract))
    }

    /// Whether a node of `kind` may be placed in `graph`.
    pub fn visible(&self, kind: Kind, graph: GraphId) -> Result<(), GraphError> {
        let body = |id: SymbolId| {
            let function = self.function(id).ok_or(GraphError::Unresolved)?;
            if function.graph == graph {
                Ok(())
            } else {
                Err(GraphError::OutOfScope)
            }
        };
        match kind {
            Kind::Get(id) | Kind::Set(id) => match self.variable(id) {
                None => Err(GraphError::Unresolved),
                Some(variable) => match variable.scope {
                    Scope::Member => Ok(()),
                    Scope::Local(owner) => body(owner),
                },
            },
            Kind::Call(id) => self.function(id).map(drop).ok_or(GraphError::Unresolved),
            Kind::Entry(id) | Kind::Return(id) => body(id),
            _ => Ok(()),
        }
    }
}
