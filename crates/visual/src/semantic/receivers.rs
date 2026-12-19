//! Whose member a node uses.
//!
//! A member of a class belongs to an instance of it. Code in a function of
//! that class, or of a class that inherits from it, runs as such an instance
//! and uses its own member unless it is given another object. All other code
//! runs as no instance of it and must be given one.

use super::{Receiver, Symbols};
use crate::document::GraphId;
use crate::graph::{DataType, Kind, Pin, PinSpec, SymbolId};

impl Symbols {
    /// The class an instance of which a node of `kind` works on. `None` for a
    /// node that uses no member of a class.
    pub fn instance_of(&self, kind: Kind) -> Option<SymbolId> {
        let id = match kind {
            Kind::Get(id) | Kind::Set(id) | Kind::Call(id) | Kind::Reference(id) => id,
            Kind::Send(_, id) => id,
            Kind::Emit(id) | Kind::Handler(id) | Kind::Await(id) => id,
            Kind::Listen(link) => link.signal,
            _ => return None,
        };
        let held = self.function(id).map(|held| held.receiver);
        let held = held.or_else(|| Some(self.taken(id)?.1.receiver));
        if held == Some(Receiver::Static) {
            return None;
        }
        Some(self.membership(id)?.0)
    }

    /// Whether code in `graph` runs as an instance of `class`.
    pub fn runs_as(&self, class: SymbolId, graph: GraphId) -> bool {
        let own = self.function_of(self.home(graph));
        let own = own.and_then(super::Function::runs_for);
        own.is_some_and(|own| self.inherits(own, class))
    }

    /// The engine value whose member a node of `kind` uses.
    fn value_target(&self, kind: Kind) -> Option<DataType> {
        let (Kind::Get(id) | Kind::Set(id) | Kind::Call(id)) = kind else {
            return None;
        };
        let (native, member) = self.native_member(id)?;
        native.instance().filter(|_| member.needs_instance())
    }

    /// The input through which a node of `kind` is given the object it works
    /// on. A handler has none: it receives the signals of its own instance.
    pub(super) fn target_pin(&self, kind: Kind) -> Option<PinSpec> {
        if matches!(kind, Kind::Handler(_) | Kind::Await(_)) {
            return None;
        }
        if matches!(kind, Kind::Call(id) if self.waits(id)) {
            return None;
        }
        let ty = match self.instance_of(kind) {
            Some(class) => DataType::Object(class),
            None => self.value_target(kind)?,
        };
        Some(PinSpec::named(Pin::Target, ty.value(), Pin::Target.label()))
    }
}
