//! The contracts of the nodes that listen to the signal of an object.

use super::{addressed, data, execution, title};
use crate::document::GraphId;
use crate::graph::{Contract, DataType, Kind, Listen, Pin, PinSpec, SymbolId, Tie, ValueType};
use crate::semantic::{Port, Receiver, Shape, Symbols};

const SOURCE: &str = "Source";
const RECEIVER: &str = "Receiver";
const LIMIT: &str = "Time limit";
const LATE: &str = "Timed out";
const LOST: &str = "Source lost";

/// Where a wait goes on when its time ran out.
pub const TIMED_OUT: Pin = Pin::Slot(0);
/// Where a wait goes on when the object that has the signal is gone.
pub const SOURCE_LOST: Pin = Pin::Slot(1);

impl Symbols {
    /// What `signal`, of this document or taken, is called and carries.
    fn carried(&self, signal: SymbolId) -> Option<(String, Vec<Port>)> {
        if let Some(held) = self.signal(signal) {
            return Some((String::from(&*held.name), held.parameters.clone()));
        }
        let ([owner, name], Shape::Signal { parameters }) = self.shape(signal)? else {
            return None;
        };
        let ports = parameters.iter().map(|held| held.port.clone());
        let mut called = title(owner, ".");
        called.push_str(name);
        Some((called, ports.collect()))
    }

    /// The types a project function takes, unless it runs without an object.
    pub(super) fn asked(&self, method: SymbolId) -> Option<Vec<DataType>> {
        if let Some(held) = self.function(method) {
            let runs = held.owner.is_some() && held.receiver == Receiver::Instance;
            let types = held.inputs.iter().map(Port::ty);
            return runs.then(|| types.collect());
        }
        let (_, held) = self.taken(method)?;
        let Shape::Function { inputs, .. } = &held.shape else {
            return None;
        };
        let types = inputs.iter().map(|taken| taken.port.ty());
        (held.receiver == Receiver::Instance).then(|| types.collect())
    }

    /// Whether `method` takes exactly what `signal` carries.
    pub fn answers(&self, signal: SymbolId, method: SymbolId) -> bool {
        // A connection runs its function at once.
        if self.waits(method) {
            return false;
        }
        let Some(((_, carried), asked)) = self.carried(signal).zip(self.asked(method)) else {
            return false;
        };
        let fits = |(given, wanted): (&Port, &DataType)| match (given.ty(), *wanted) {
            (DataType::Object(given), DataType::Object(wanted)) => self.inherits(given, wanted),
            (given, wanted) => given == wanted,
        };
        carried.len() == asked.len() && carried.iter().zip(&asked).all(fits)
    }

    fn source_pin(&self, kind: Kind) -> Option<PinSpec> {
        let class = self.instance_of(kind)?;
        let ty = DataType::Object(class).value();
        Some(PinSpec::named(Pin::Target, ty, SOURCE))
    }

    pub(super) fn await_contract(&self, signal: SymbolId) -> Option<Contract> {
        let (name, ports) = self.carried(signal)?;
        let limit = PinSpec::named(Pin::Seconds, DataType::Float.value(), LIMIT);
        let inputs = Vec::from([execution(Pin::Enter), limit]);
        let mut outputs = super::pins(Some(Pin::Completed), &ports);
        outputs.push(PinSpec::named(TIMED_OUT, ValueType::Execution, LATE));
        outputs.push(PinSpec::named(SOURCE_LOST, ValueType::Execution, LOST));
        let inputs = addressed(inputs, self.source_pin(Kind::Await(signal)));
        Some(Contract::resolved(&title("Await ", &name), inputs, outputs))
    }

    pub(super) fn listen_contract<'a>(
        &self,
        link: Listen,
        graph_name: impl Fn(GraphId) -> Option<&'a str>,
    ) -> Option<Contract> {
        let (signal, _) = self.carried(link.signal)?;
        let mut name = title(
            match link.tie {
                Tie::Connect { .. } => "Connect ",
                Tie::Disconnect => "Disconnect ",
                Tie::DisconnectAll => "Disconnect all ",
                Tie::Asks => "Is connected ",
            },
            &signal,
        );
        let mut inputs = Vec::new();
        if link.runs() {
            inputs.push(execution(Pin::Enter));
        }
        inputs.extend(self.source_pin(Kind::Listen(link)));
        if let Some(method) = link.method {
            self.asked(method)?;
            let (class, _) = self.membership(method)?;
            let ty = DataType::Object(class).value();
            inputs.push(PinSpec::named(Pin::Value, ty, RECEIVER));
            name.push_str(" → ");
            name.push_str(match self.function(method) {
                Some(function) => graph_name(function.graph)?,
                None => self.shape(method)?.0[1],
            });
        }
        let outputs = Vec::from([if link.runs() {
            execution(Pin::Next)
        } else {
            data(Pin::Result, DataType::Boolean)
        }]);
        Some(Contract::resolved(&name, inputs, outputs))
    }
}
