//! Whose member a node uses.
//!
//! A member of a class belongs to an instance of it. Code in a function of
//! that class, or of a class that inherits from it, runs as such an instance
//! and uses its own member unless it is given another object. All other code
//! runs as no instance of it and must be given one.

use super::Symbols;
use crate::document::GraphId;
use crate::graph::{DataType, Kind, Pin, PinSpec, SymbolId};

impl Symbols {
    /// The class an instance of which a node of `kind` works on. `None` for a
    /// node that uses no member of a class.
    pub fn instance_of(&self, kind: Kind) -> Option<SymbolId> {
        let id = match kind {
            Kind::Get(id) | Kind::Set(id) | Kind::Call(id) => id,
            Kind::Emit(id) | Kind::Handler(id) | Kind::Await(id) => id,
            _ => return None,
        };
        Some(self.membership(id)?.0)
    }

    /// Whether code in `graph` runs as an instance of `class`.
    pub fn runs_as(&self, class: SymbolId, graph: GraphId) -> bool {
        let context = self.context(graph);
        context.is_some_and(|own| self.inherits(own, class))
    }

    /// The input through which a node of `kind` is given the object it works
    /// on. A handler has none: it receives the signals of its own instance.
    pub(super) fn target_pin(&self, kind: Kind) -> Option<PinSpec> {
        if matches!(kind, Kind::Handler(_) | Kind::Await(_)) {
            return None;
        }
        let ty = DataType::Object(self.instance_of(kind)?).value();
        Some(PinSpec::named(Pin::Target, ty, Pin::Target.label()))
    }
}
