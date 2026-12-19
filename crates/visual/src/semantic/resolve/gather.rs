//! The contracts of the nodes that go over a list with a function, of those
//! that take several values and of a reference to a function.

use super::{addressed, data, execution, pins, title};
use crate::document::GraphId;
use crate::graph::{
    Audience, Builtin, Contract, DataType, Element, Gather, Kind, Pin, PinSpec, Several, SymbolId,
};
use crate::semantic::{PEER, Port, Purity, SENT, Shape, Symbols};

const START: &str = "Start";
const TEMPLATE: &str = "Template";

fn numbered(at: u8) -> String {
    let mut name = String::from("{");
    name.push_str(&at.to_string());
    name.push('}');
    name
}

impl Symbols {
    /// What `function` takes and gives for an item of a list: it is pure,
    /// needs no object and gives one value.
    fn worker(&self, function: SymbolId) -> Option<(Vec<Port>, DataType)> {
        if self.purity(function)? != Purity::Pure
            || self.instance_of(Kind::Call(function)).is_some()
        {
            return None;
        }
        if let Some(held) = self.function(function) {
            let [given] = held.outputs.as_slice() else {
                return None;
            };
            return Some((held.inputs.clone(), given.ty()));
        }
        let (_, taken) = self.taken(function)?;
        let Shape::Function {
            inputs, outputs, ..
        } = &taken.shape
        else {
            return None;
        };
        let [given] = outputs.as_slice() else {
            return None;
        };
        let inputs = inputs.iter().map(|taken| taken.port.clone());
        Some((inputs.collect(), given.port.ty()))
    }

    /// The contract of going over a list with `function`. What the function
    /// takes beyond the item is given once, for all of them.
    pub(super) fn gather_contract<'a>(
        &self,
        gather: Gather,
        function: SymbolId,
        graph_name: impl Fn(GraphId) -> Option<&'a str>,
    ) -> Option<Contract> {
        let (ports, given) = self.worker(function)?;
        let mut ports = ports.iter();
        let before = match gather {
            Gather::Reduce => Some(ports.next()?.ty()).filter(|held| *held == given),
            _ => Some(given),
        };
        let before = before?;
        let item = Element::of(ports.next()?.ty())?;
        let items = DataType::List(item);
        let result = match gather {
            Gather::Map => DataType::List(Element::of(given)?),
            Gather::Reduce => given,
            Gather::Filter if given == DataType::Boolean => items,
            Gather::Any | Gather::All if given == DataType::Boolean => given,
            Gather::Sort
                if matches!(given, DataType::Integer | DataType::Float | DataType::Text) =>
            {
                items
            }
            _ => return None,
        };
        let mut inputs = Vec::from([data(Pin::Value, items)]);
        if gather == Gather::Reduce {
            inputs.push(PinSpec::named(Pin::Start, before.value(), START));
        }
        inputs.extend(
            ports.map(|held| PinSpec::named(Pin::Port(held.id), held.ty().value(), &held.name)),
        );
        let name = match self.function(function) {
            Some(held) => graph_name(held.graph)?,
            None => self.shape(function)?.0[1],
        };
        let outputs = Vec::from([data(Pin::Result, result)]);
        Some(Contract::resolved(
            &title(gather.verb(), name),
            inputs,
            outputs,
        ))
    }

    pub(super) fn several_contract(&self, several: Several) -> Option<Contract> {
        several.counting(several.count())?;
        let slots = |ty: DataType| {
            (0..several.count())
                .map(move |at| PinSpec::named(Pin::Slot(at), ty.value(), &numbered(at)))
        };
        let (name, inputs, result) = match several {
            Several::List(of, _) => {
                let ty = DataType::List(of);
                if !self.declares_type(ty) {
                    return None;
                }
                let name = title("Make ", &self.type_name(ty));
                (name, slots(of.ty()).collect(), ty)
            }
            Several::Text(_) => {
                let template = PinSpec::named(Pin::Value, DataType::Text.value(), TEMPLATE);
                let inputs = std::iter::once(template).chain(slots(DataType::Text));
                (
                    String::from("Format Text"),
                    inputs.collect(),
                    DataType::Text,
                )
            }
        };
        let outputs = Vec::from([data(Pin::Result, result)]);
        Some(Contract::resolved(&name, inputs, outputs))
    }

    /// The contract of asking others for a function: what it takes, and whether
    /// the request was sent.
    pub(super) fn send_contract<'a>(
        &self,
        to: Audience,
        function: SymbolId,
        graph_name: impl Fn(GraphId) -> Option<&'a str>,
    ) -> Option<Contract> {
        if !self.is_remote(function) {
            return None;
        }
        let (name, ports) = match self.function(function) {
            Some(held) => (graph_name(held.graph)?, held.inputs.clone()),
            None => {
                let ([_, name], shape) = self.shape(function)?;
                let ports = shape.ports().map(|taken| taken.port.clone());
                (name, ports.collect())
            }
        };
        let peer = PinSpec::named(PEER, DataType::Integer.value(), "Peer");
        let mut inputs = pins(Some(Pin::Enter), &ports);
        if to == Audience::One {
            inputs.insert(1, peer);
        }
        let sent = PinSpec::named(SENT, DataType::Boolean.value(), "Sent");
        Some(Contract::resolved(
            &title(to.verb(), name),
            addressed(inputs, self.target_pin(Kind::Send(to, function))),
            Vec::from([execution(Pin::Next), sent]),
        ))
    }

    pub(super) fn reference_contract<'a>(
        &self,
        function: SymbolId,
        graph_name: impl Fn(GraphId) -> Option<&'a str>,
    ) -> Option<Contract> {
        self.asked(function)?;
        let name = match self.function(function) {
            Some(held) => graph_name(held.graph)?,
            None => self.shape(function)?.0[1],
        };
        let target = self.target_pin(Kind::Reference(function));
        let ty = DataType::Builtin(Builtin::Callable);
        Some(Contract::resolved(
            &title("Reference to ", name),
            addressed(Vec::new(), target),
            Vec::from([data(Pin::Result, ty)]),
        ))
    }
}
