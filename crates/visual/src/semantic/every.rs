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
        let ports = self.functions.iter();
        let ports = ports.flat_map(|f| f.inputs.iter().chain(&f.outputs));
        let fields = self.structures.iter().flat_map(|s| &s.fields);
        let parameters = self.signals.iter().flat_map(|s| &s.parameters);
        let tunnels = self.macros.iter();
        let tunnels = tunnels.flat_map(|m| m.inputs.iter().chain(&m.outputs));
        let carried = tunnels.filter_map(|tunnel| match &tunnel.carries {
            Carries::Data(value) => Some(value),
            Carries::Execution => None,
        });
        let taken = self.imports.iter().flat_map(|import| &import.members);
        let taken = taken.flat_map(|member| member.shape.defaults());
        let natives = self.natives.iter().flat_map(|native| &native.members);
        let natives = natives.flat_map(|member| member.shape.defaults());
        let variables = self.variables.iter().map(|variable| &variable.default);
        let classes = self.classes.iter().flat_map(|class| &class.defaults);
        let variables = variables.chain(classes.map(|(_, value)| value));
        let named = ports.chain(fields).chain(parameters);
        variables
            .chain(named.map(|port: &Port| &port.default))
            .chain(carried)
            .chain(taken)
            .chain(natives)
    }
}
