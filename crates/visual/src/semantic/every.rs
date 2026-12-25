//! What the declarations of a document hold, all of them in turn.

use super::{Carries, Port, Symbols};
use crate::graph::{Literal, SymbolId};

impl Symbols {
    /// Every identity the table assigns, including those of ports, fields,
    /// cases and tunnels.
    pub fn each_identity(&self, mut visit: impl FnMut(SymbolId)) {
        for variable in &self.variables {
            visit(variable.id);
        }
        for function in &self.functions {
            visit(function.id);
            for port in function.inputs.iter().chain(&function.outputs) {
                visit(port.id);
            }
        }
        for structure in &self.structures {
            visit(structure.id);
            structure.fields.iter().for_each(|field| visit(field.id));
        }
        for enumeration in &self.enumerations {
            visit(enumeration.id);
            enumeration.cases.iter().for_each(|case| visit(case.id));
        }
        for signal in &self.signals {
            visit(signal.id);
            signal.parameters.iter().for_each(|port| visit(port.id));
        }
        for class in &self.classes {
            visit(class.id);
        }
        for import in &self.imports {
            visit(import.id);
            for member in &import.members {
                visit(member.id);
                member.shape.ports().for_each(|taken| visit(taken.port.id));
            }
        }
        for item in &self.macros {
            visit(item.id);
            for tunnel in item.inputs.iter().chain(&item.outputs) {
                visit(tunnel.id);
            }
        }
        self.contents.iter().for_each(|held| visit(held.id));
        for native in &self.natives {
            visit(native.id);
            for member in &native.members {
                visit(member.id);
                member.shape.ports().for_each(|taken| visit(taken.port.id));
            }
        }
    }

    /// Every typed default of the declarations. The rows of the tables are
    /// values of their own.
    pub fn each_default(&self) -> impl Iterator<Item = &Literal> {
        self.held_defaults().map(|(_, value)| value)
    }

    /// Every typed default, with the declaration that states it.
    pub(crate) fn held_defaults(&self) -> impl Iterator<Item = (SymbolId, &Literal)> {
        fn port(holder: SymbolId) -> impl Fn(&Port) -> (SymbolId, &Literal) {
            move |port| (holder, &port.default)
        }
        let ports = self.functions.iter().flat_map(|held| {
            let both = held.inputs.iter().chain(&held.outputs);
            both.map(port(held.id))
        });
        let fields = self.structures.iter();
        let fields = fields.flat_map(|held| held.fields.iter().map(port(held.id)));
        let parameters = self.signals.iter();
        let parameters = parameters.flat_map(|held| held.parameters.iter().map(port(held.id)));
        let tunnels = self.macros.iter().flat_map(|held| {
            let both = held.inputs.iter().chain(&held.outputs);
            both.filter_map(|tunnel| match &tunnel.carries {
                Carries::Data(value) => Some((held.id, value)),
                Carries::Execution => None,
            })
        });
        let taken = self.imports.iter().flat_map(|import| {
            let members = import.members.iter();
            let values = members.flat_map(|member| member.shape.defaults());
            values.map(|value| (import.id, value))
        });
        let natives = self.natives.iter().flat_map(|native| {
            let members = native.members.iter();
            let values = members.flat_map(|member| member.shape.defaults());
            values.map(|value| (native.id, value))
        });
        let variables = self.variables.iter();
        let variables = variables.map(|held| (held.id, &held.default));
        let classes = self.classes.iter().flat_map(|class| {
            let starts = class.defaults.iter();
            starts.map(|(_, value)| (class.id, value))
        });
        variables
            .chain(classes)
            .chain(ports)
            .chain(fields)
            .chain(parameters)
            .chain(tunnels)
            .chain(taken)
            .chain(natives)
    }
}
