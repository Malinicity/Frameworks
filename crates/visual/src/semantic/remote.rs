//! Functions that the games of other players can ask this one to run.

use super::{Function, Purity, Receiver, Symbols};
use crate::graph::{Builtin, DataType, Pin, SymbolId};

/// Whose request is let in.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Caller {
    /// The one that has authority over the object.
    #[default]
    Authority,
    Anyone,
}

impl Caller {
    pub const ALL: [Self; 2] = [Self::Authority, Self::Anyone];
}

impl std::fmt::Display for Caller {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Authority => "Who has authority",
            Self::Anyone => "Anyone",
        })
    }
}

/// How a request travels.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Transfer {
    /// It arrives, and in order.
    #[default]
    Reliable,
    /// It may be lost or arrive late.
    Unreliable,
    /// It may be lost; one that arrives after a later one is dropped.
    Ordered,
}

impl Transfer {
    pub const ALL: [Self; 3] = [Self::Reliable, Self::Unreliable, Self::Ordered];
}

impl std::fmt::Display for Transfer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Reliable => "Reliable",
            Self::Unreliable => "Unreliable",
            Self::Ordered => "Unreliable, in order",
        })
    }
}

/// What is said of a function to let others ask for it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Remote {
    pub caller: Caller,
    /// Whether who asks everyone runs it too.
    pub local: bool,
    pub transfer: Transfer,
    /// What travels in one channel does not wait for what is in another.
    pub channel: u8,
    /// The function of the class that lets a request in or not, given the
    /// same values.
    pub check: Option<SymbolId>,
}

/// What a request for a function gives: whether it was sent.
pub const SENT: Pin = Pin::Slot(0);
/// Who a request for one is sent to.
pub const PEER: Pin = Pin::Slot(1);

/// Whether a value of `ty` means the same in another game: not an object, a
/// file, or a handle of the engine.
fn travels(ty: DataType) -> bool {
    match ty {
        DataType::Boolean | DataType::Integer | DataType::Float | DataType::Text => true,
        DataType::Enum(_) => true,
        DataType::Builtin(of) => !matches!(of, Builtin::Rid | Builtin::Callable),
        DataType::List(of) => travels(of.ty()),
        DataType::Set(by) => travels(by.ty()),
        DataType::Map(by, of) => travels(by.ty()) && travels(of.ty()),
        DataType::Struct(_) | DataType::Object(_) | DataType::Weak(_) | DataType::Stored(_) => {
            false
        }
    }
}

impl Symbols {
    /// Whether others can ask for a function, declared here or taken.
    pub fn is_remote(&self, id: SymbolId) -> bool {
        match self.function(id) {
            Some(held) => held.remote.is_some(),
            None => self.taken(id).is_some_and(|(_, held)| held.remote),
        }
    }

    /// Whether `check` can let in or refuse requests for `function`.
    pub fn guards(&self, check: SymbolId, function: &Function) -> bool {
        let types = |held: &Function| -> Vec<DataType> {
            held.inputs.iter().map(super::Port::ty).collect()
        };
        let owner = function.owner;
        self.function(check).is_some_and(|held| {
            let outputs: Vec<DataType> = held.outputs.iter().map(super::Port::ty).collect();
            held.id != function.id
                && held.purity == Purity::Pure
                && held.receiver == Receiver::Instance
                && owner
                    .is_some_and(|own| held.owner.is_some_and(|class| self.inherits(own, class)))
                && types(held) == types(function)
                && outputs == [DataType::Boolean]
        })
    }

    /// Whether what a function says of being asked for by others can be done.
    pub fn is_askable(&self, function: &Function) -> bool {
        let Some(remote) = function.remote else {
            return true;
        };
        let class = function.runs_for();
        let in_scene = class.is_some_and(|class| {
            !self.is_interface(class) && self.engine_lineage(class).contains(&"Node")
        });
        in_scene
            && function.outputs.is_empty()
            && function.inputs.iter().all(|port| travels(port.ty()))
            && remote.check.is_none_or(|id| self.guards(id, function))
    }
}
