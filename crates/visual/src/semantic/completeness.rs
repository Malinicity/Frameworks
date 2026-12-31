//! Whether a stored value says enough for a program to start from it.
//!
//! [`Literal::Absent`] is a type whose value has not been given, and is the
//! only thing that makes a value incomplete. [`Literal::Null`] is a value. A
//! record lists the fields that differ from their defaults, so it is complete
//! when each field is, by its own value or by its default.

use super::{Carries, Symbols};
use crate::graph::{Flow, Kind, Literal, Node, Pin, SymbolId, ValueType};
use std::collections::BTreeMap;

impl Symbols {
    /// Whether `value` is a whole value under these declarations. A value of
    /// a structure that is no longer declared is reported as a missing type,
    /// not as a missing value.
    pub fn is_complete(&self, value: &Literal) -> bool {
        // Structures cannot contain themselves by value, so this many levels
        // reach the end of any admitted value.
        let depth = self.structures.len() + crate::graph::MAX_DEPTH;
        self.complete_within(value, depth, &mut BTreeMap::new())
    }

    /// The first row of the table `id` declares that lacks a value: its number
    /// counted from one, its name and, when one field lacks it, that field's name.
    pub fn first_gap(&self, id: SymbolId) -> Option<(usize, &str, Option<&str>)> {
        let table = self.content(id)?.table()?;
        let mut rows = table.rows.iter().enumerate();
        let (at, row) = rows.find(|(_, row)| !self.is_complete(&row.value))?;
        let field = match &row.value {
            Literal::Record { fields, .. } => {
                let owner = self.structure(table.of)?;
                owner.fields.iter().find(|field| {
                    let given = fields.iter().find(|(id, _)| *id == field.id);
                    !self.is_complete(given.map_or(&field.default, |(_, held)| held))
                })
            }
            _ => None,
        };
        Some((at + 1, &row.name, field.map(|held| &*held.name)))
    }

    /// `defaults` remembers, per field, whether its default is whole: a
    /// structure can be reached by exponentially many paths.
    fn complete_within(
        &self,
        value: &Literal,
        depth: usize,
        defaults: &mut BTreeMap<SymbolId, bool>,
    ) -> bool {
        let Some(left) = depth.checked_sub(1) else {
            return false;
        };
        match value {
            Literal::Absent(_) => false,
            Literal::Record { of, fields } => self.structure(*of).is_none_or(|owner| {
                owner.fields.iter().all(|field| {
                    let given = fields.iter().find(|(id, _)| *id == field.id);
                    if let Some((_, held)) = given {
                        return self.complete_within(held, left, defaults);
                    }
                    if let Some(known) = defaults.get(&field.id) {
                        return *known;
                    }
                    let whole = self.complete_within(&field.default, left, defaults);
                    defaults.insert(field.id, whole);
                    whole
                })
            }),
            Literal::List { items, .. } | Literal::Set { items, .. } => items
                .iter()
                .all(|held| self.complete_within(held, left, defaults)),
            Literal::Map { entries, .. } => entries.iter().all(|(key, held)| {
                self.complete_within(key, left, defaults)
                    && self.complete_within(held, left, defaults)
            }),
            _ => true,
        }
    }

    /// The value input `pin` of `node` takes while nothing is connected to it.
    /// There is none for the inputs somebody has to give a value to.
    pub fn resting(&self, node: &Node, pin: Pin) -> Option<Literal> {
        if let Some(value) = node.given(pin) {
            return Some(value.clone());
        }
        if matches!(
            node.kind(),
            Kind::Set(_) | Kind::Return(_) | Kind::Outputs(_)
        ) {
            return None;
        }
        let value = match (self.input_default(node.kind(), pin), node.input_type(pin)?) {
            (Some(value), _) => value.clone(),
            (None, ValueType::Data(ty)) => Literal::default_of(ty),
            (None, _) => return None,
        };
        self.is_complete(&value).then_some(value)
    }

    /// The value an input of a node of `kind` takes while nothing is
    /// connected to it, for the inputs whose value a declaration supplies.
    pub fn input_default(&self, kind: Kind, pin: Pin) -> Option<&Literal> {
        if let (Kind::Service(service, _), Pin::Slot(at)) = (kind, pin) {
            return service.default(at);
        }
        if let Kind::Timeline(_) = kind {
            return super::resolve::given(pin);
        }
        let Pin::Port(id) = pin else {
            const ONE: Literal = Literal::Integer(1);
            // A range goes up one by one unless its author says otherwise.
            let steps = kind == Kind::Flow(Flow::For) && pin == Pin::Step;
            return steps.then_some(&ONE);
        };
        if let Kind::Call(member)
        | Kind::Parent(member)
        | Kind::Emit(member)
        | Kind::Send(_, member)
        | Kind::Gather(_, member) = kind
            && let Some((_, shape)) = self.shape(member)
        {
            let mut ports = shape.ports();
            return Some(&ports.find(|taken| taken.port.id == id)?.port.default);
        }
        let ports = match kind {
            Kind::Call(function)
            | Kind::Parent(function)
            | Kind::Send(_, function)
            | Kind::Gather(_, function) => &self.function(function)?.inputs,
            Kind::Emit(signal) => &self.signal(signal)?.parameters,
            Kind::Make(structure) => &self.structure(structure)?.fields,
            Kind::With(field) => return Some(&self.field(field)?.1.default),
            Kind::Expand(used) => {
                let mut tunnels = self.expansion(used)?.inputs.iter();
                return match &tunnels.find(|tunnel| tunnel.id == id)?.carries {
                    Carries::Data(value) => Some(value),
                    Carries::Execution => None,
                };
            }
            _ => return None,
        };
        let port = ports.iter().find(|port| port.id == id)?;
        Some(&port.default)
    }
}
