//! What a drafted change implies for the rest of the document: nodes of
//! removed declarations, connections whose pin is gone or changed type, and
//! stored values that no longer fit their type.

use super::{Draft, Impact, Plan};
use crate::authoring::{Authoring, Slot, StructureError};
use crate::document::{GraphId, same_name, valid_graph_name};
use crate::graph::{Literal, Node, NodeId, Nominals, Rewrite, SymbolId, ValueType};
use crate::semantic::{Carries, Symbols};
use std::sync::Arc;

impl Authoring {
    /// The name of `graph` once `draft` is applied.
    fn name_after<'a>(&'a self, draft: &'a Draft, graph: GraphId) -> Option<&'a str> {
        if let Some((_, inserted)) = draft.insert.iter().find(|(_, named)| named.id == graph) {
            return Some(&inserted.name);
        }
        if draft.remove.contains(&graph) {
            return None;
        }
        match draft.renames.iter().find(|(id, _)| *id == graph) {
            Some((_, name)) => Some(name),
            None => self.name(graph),
        }
    }

    fn admit_graph_names(&self, draft: &Draft) -> Result<(), StructureError> {
        if draft.renames.is_empty() && draft.insert.is_empty() {
            return Ok(());
        }
        let kept = self.slots.iter().map(|slot| slot.id);
        let kept = kept.filter(|id| !draft.remove.contains(id));
        let new = draft.insert.iter().map(|(_, named)| named.id);
        let mut names: Vec<&str> = Vec::new();
        for graph in kept.chain(new) {
            let Some(name) = self.name_after(draft, graph) else {
                continue;
            };
            if !valid_graph_name(name) {
                return Err(StructureError::InvalidName);
            }
            if names.iter().any(|other| same_name(other, name)) {
                return Err(StructureError::NameTaken);
            }
            names.push(name);
        }
        Ok(())
    }

    /// Admit the drafted declarations and add what they imply for every graph
    /// that stays.
    pub(in crate::authoring) fn consequences(
        &self,
        mut draft: Draft,
    ) -> Result<Plan, StructureError> {
        let mut impact = draft.impact;
        if !draft.adopted {
            impact.values += conform_defaults(&mut draft.symbols);
        }
        let orphaned = |value: &Literal| {
            let ty = value.data_type();
            self.symbols.declares_type(ty) && !draft.symbols.declares_type(ty)
        };
        impact.types += draft.symbols.each_default().filter(|v| orphaned(v)).count();
        self.admit_graph_names(&draft)?;
        draft
            .symbols
            .admit(|id| self.name_after(&draft, id), draft.next_symbol)?;
        for graph in &draft.remove {
            impact.graphs += 1;
            if let Some(slot) = self.slots.iter().find(|slot| slot.id == *graph) {
                impact.body_nodes += slot.session.graph().nodes().count();
            }
            if let Some(removed) = self.symbols.function_of(*graph) {
                impact.locals += self.symbols.locals(removed.id).count();
            }
        }
        let nominals = draft.symbols.nominals();
        let mut rewrites = std::mem::take(&mut draft.rewrites);
        for slot in &self.slots {
            if draft.adopted || draft.remove.contains(&slot.id) {
                continue;
            }
            let position = rewrites.iter().position(|(graph, _)| *graph == slot.id);
            let mut rewrite = match position {
                Some(index) => std::mem::take(&mut rewrites.swap_remove(index).1),
                None => Rewrite::default(),
            };
            self.extend_rewrite(slot, (&draft, &nominals), &mut rewrite, &mut impact);
            if !rewrite.is_empty() {
                rewrites.push((slot.id, rewrite));
            }
        }
        rewrites.sort_by_key(|(graph, _)| *graph);
        draft.rewrites = rewrites;
        Ok(Plan {
            instance: Arc::clone(&self.instance),
            stamp: self.stamp,
            impact,
            draft,
        })
    }

    /// Add to `rewrite` what the drafted declarations imply for one graph.
    fn extend_rewrite(
        &self,
        slot: &Slot,
        (draft, nominals): (&Draft, &Nominals),
        rewrite: &mut Rewrite,
        impact: &mut Impact,
    ) {
        let graph = slot.session.graph();
        let removed = |id: SymbolId| self.symbols.declares(id) && !draft.symbols.declares(id);
        // What the refactor itself deletes is its purpose, not a consequence.
        let planned = rewrite.delete.clone();
        for node in graph.nodes() {
            if node.kind().mentions().any(removed) && !rewrite.delete.contains(&node.id()) {
                rewrite.delete.push(node.id());
            }
        }
        impact.nodes += rewrite.delete.len() - planned.len();
        rewrite.delete.sort_unstable();
        for node in graph.nodes() {
            let Some(held) = node.literal() else {
                continue;
            };
            if rewrite.delete.binary_search(&node.id()).is_ok() {
                continue;
            }
            let conformed = draft.symbols.conform(held);
            // A literal node always holds a value of its type, even if that is
            // the explicit absence of one.
            if conformed != *held {
                rewrite.literals.push((node.id(), conformed));
                impact.values += 1;
            }
        }
        let resolved = |node: &Node| {
            let name = |id: GraphId| self.name_after(draft, id);
            draft.symbols.contract(node.kind(), name)
        };
        let gone = |id: NodeId| rewrite.delete.binary_search(&id).is_ok();
        let mut disconnect = Vec::new();
        for link in graph.edges() {
            if rewrite.disconnect.contains(&(link.from, link.to)) {
                impact.links += 1;
                continue;
            }
            if gone(link.from.node) || gone(link.to.node) {
                let purposely =
                    planned.contains(&link.from.node) || planned.contains(&link.to.node);
                impact.links += usize::from(!purposely);
                continue;
            }
            let (Some(from), Some(to)) = (graph.node(link.from.node), graph.node(link.to.node))
            else {
                continue;
            };
            if !from.kind().is_resolved() && !to.kind().is_resolved() {
                continue;
            }
            let output = match resolved(from) {
                Some(contract) => contract.output(link.from.pin).map(|spec| spec.ty),
                None => from.output_type(link.from.pin),
            };
            let input = match resolved(to) {
                Some(contract) => contract.input(link.to.pin).map(|spec| spec.ty),
                None => to.input_type(link.to.pin),
            };
            // A missing declaration leaves no evidence against the type of
            // its connections. A port that is gone removes them regardless.
            if let (Some(output), Some(input)) = (output, input)
                && (output == ValueType::Unknown || input == ValueType::Unknown)
            {
                continue;
            }
            let fits = output
                .zip(input)
                .map(|(from, to)| nominals.carried(from, to));
            if !matches!(fits, Some(Ok(_))) {
                disconnect.push((link.from, link.to));
                impact.links += 1;
            }
        }
        rewrite.disconnect.append(&mut disconnect);
    }
}

/// Bring every default of `symbols` in line with the types it declares.
/// Returns how many changed.
fn conform_defaults(symbols: &mut Symbols) -> usize {
    let reference = symbols.clone();
    let mut changed = 0;
    let mut conform = |value: &mut Literal| {
        let conformed = reference.conform(value);
        if conformed != *value {
            *value = conformed;
            changed += 1;
        }
    };
    for variable in &mut symbols.variables {
        conform(&mut variable.default);
    }
    for function in &mut symbols.functions {
        let ports = function.inputs.iter_mut().chain(&mut function.outputs);
        ports.for_each(|port| conform(&mut port.default));
    }
    for structure in &mut symbols.structures {
        let fields = structure.fields.iter_mut();
        fields.for_each(|field| conform(&mut field.default));
    }
    for signal in &mut symbols.signals {
        let parameters = signal.parameters.iter_mut();
        parameters.for_each(|port| conform(&mut port.default));
    }
    for item in &mut symbols.macros {
        for tunnel in item.inputs.iter_mut().chain(&mut item.outputs) {
            if let Carries::Data(value) = &mut tunnel.carries {
                conform(value);
            }
        }
    }
    changed
}
