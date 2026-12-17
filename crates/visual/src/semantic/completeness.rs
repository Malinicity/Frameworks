//! Whether a stored value says enough for a program to start from it.
//!
//! [`Literal::Absent`] is a type whose value has not been given, and is the
//! only thing that makes a value incomplete. [`Literal::Null`] is a value. A
//! record lists the fields that differ from their defaults, so it is complete
//! when each field is, by its own value or by its default.

use super::{Carries, Symbols};
use crate::graph::{Kind, Literal, Pin};

impl Symbols {
    /// Whether `value` is a whole value under these declarations. A value of
    /// a structure that is no longer declared is reported as a missing type,
    /// not as a missing value.
    pub fn is_complete(&self, value: &Literal) -> bool {
        // Structures cannot contain themselves by value, so this many levels
        // reach the end of any admitted value.
        self.complete_within(value, self.structures.len() + crate::graph::MAX_DEPTH)
    }

    fn complete_within(&self, value: &Literal, depth: usize) -> bool {
        let Some(left) = depth.checked_sub(1) else {
            return false;
        };
        let whole = |held: &Literal| self.complete_within(held, left);
        match value {
            Literal::Absent(_) => false,
            Literal::Record { of, fields } => self.structure(*of).is_none_or(|owner| {
                owner.fields.iter().all(|field| {
                    let given = fields.iter().find(|(id, _)| *id == field.id);
                    whole(given.map_or(&field.default, |(_, held)| held))
                })
            }),
            Literal::List { items, .. } | Literal::Set { items, .. } => items.iter().all(whole),
            Literal::Map { entries, .. } => {
                entries.iter().all(|(key, held)| whole(key) && whole(held))
            }
            _ => true,
        }
    }

    /// The value an input of a node of `kind` takes while nothing is
    /// connected to it, for the inputs whose value a declaration supplies.
    pub fn input_default(&self, kind: Kind, pin: Pin) -> Option<&Literal> {
        let Pin::Port(id) = pin else {
            return None;
        };
        let ports = match kind {
            Kind::Call(function) => &self.function(function)?.inputs,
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
