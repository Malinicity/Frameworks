//! What a drafted change implies for the rest of the document: nodes of
//! removed declarations, connections whose pin is gone or changed type, and
//! stored values that no longer fit their type.

use super::{Cell, Draft, Impact, Plan};
use crate::authoring::{Authoring, Slot, StructureError};
use crate::document::{GraphId, same_name, valid_graph_name};
use crate::graph::{
    Contract, Endpoint, Graph, Literal, Node, NodeId, Nominals, PinSpec, Rewrite, SymbolId,
    ValueType, Wire,
};
use crate::semantic::{Carries, Content, Symbols};
use std::sync::Arc;

impl Authoring {
    /// The name of `graph` once `draft` is applied.
    pub(in crate::authoring) fn name_after<'a>(
        &'a self,
        draft: &'a Draft,
        graph: GraphId,
    ) -> Option<&'a str> {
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
        let mut cells = Vec::new();
        if !draft.adopted {
            let lost = (&mut cells, &mut impact.emptied);
            impact.values += conform_defaults(&mut draft.symbols, &self.symbols, lost);
            impact.values += conform_starts(&mut draft.symbols);
            conform_exports(&mut draft.symbols);
            conform_checks(&mut draft.symbols);
        }
        let orphaned = |value: &Literal| {
            let ty = value.data_type();
            self.symbols.declares_type(ty) && !draft.symbols.declares_type(ty)
        };
        impact.types += draft.symbols.each_default().filter(|v| orphaned(v)).count();
        let tables = draft.symbols.contents.iter().filter_map(Content::table);
        let declares = |held: &Symbols, id| held.structure(id).is_some();
        let orphaned = |of| declares(&self.symbols, of) && !declares(&draft.symbols, of);
        impact.types += tables.filter(|held| orphaned(held.of)).count();
        self.admit_graph_names(&draft)?;
        draft
            .symbols
            .admit(|id| self.name_after(&draft, id), draft.next_symbol)?;
        // A graph that is replaced is not lost.
        let replaced = |id: GraphId| !draft.adopted && draft.insert.iter().any(|(_, g)| g.id == id);
        for graph in draft.remove.iter().filter(|id| !replaced(**id)) {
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
            cells,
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
            if rewrite.delete.binary_search(&node.id()).is_ok() {
                continue;
            }
            let (given, changed) = node.conformed(|value| draft.symbols.conform(value));
            if changed > 0 {
                let mut held = rewrite.given.iter_mut();
                match held.find(|(id, _)| *id == node.id()) {
                    Some((_, pending)) => {
                        *pending = pending.changed(|value| draft.symbols.conform(value));
                    }
                    None => rewrite.given.push((node.id(), given)),
                }
                impact.values += changed;
            }
            let Some(held) = node.literal() else {
                continue;
            };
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
        // Each bridge is a connection that goes on elsewhere, not one lost.
        let bridged = bridges(graph, resolved, gone);
        impact.links = impact.links.saturating_sub(bridged.len());
        rewrite.moved.extend(bridged);
    }
}

/// What keeps execution going past nodes that stop taking part in it, such as
/// a call that became pure: what led into one now leads to where it went on to.
fn bridges(
    graph: &Graph,
    resolved: impl Fn(&Node) -> Option<Arc<Contract>>,
    gone: impl Fn(NodeId) -> bool,
) -> Vec<(Wire, Wire)> {
    let executes = |spec: &PinSpec| spec.ty == ValueType::Execution;
    let stops = |node: &&Node| {
        node.is_passable()
            && resolved(node)
                .is_some_and(|now| !now.inputs().iter().chain(now.outputs()).any(executes))
    };
    // In the order of their identities, as the graph holds them.
    let passed: Vec<NodeId> = graph.nodes().filter(stops).map(Node::id).collect();
    let passes = |id: NodeId| passed.binary_search(&id).is_ok();
    let onward = |id: NodeId| {
        let way = graph.node(id)?.way_out()?;
        let mut links = graph.edges();
        let taken = links.find(|link| link.from == Endpoint { node: id, pin: way });
        taken.map(|link| link.to)
    };
    let mut made = Vec::new();
    for link in graph.edges() {
        let source = graph.node(link.from.node);
        let execution = source.and_then(|node| node.output_type(link.from.pin));
        if execution != Some(ValueType::Execution)
            || !passes(link.to.node)
            || passes(link.from.node)
            || gone(link.from.node)
        {
            continue;
        }
        // A run of them can close on itself: it is walked once at most.
        let mut reached = onward(link.to.node);
        for _ in 0..passed.len() {
            match reached {
                Some(end) if passes(end.node) => reached = onward(end.node),
                _ => break,
            }
        }
        // Nothing connects to itself: a way that only led back is let go, as
        // refusing it would hold back the whole change.
        let stays =
            |end: &Endpoint| !passes(end.node) && !gone(end.node) && end.node != link.from.node;
        if let Some(end) = reached.filter(stays) {
            made.push((Wire::Existing(link.from), Wire::Existing(end)));
        }
    }
    made
}

/// Let go of what no longer stands of how Godot shows the members: all of it
/// for one that belongs to no class now, and the functions that are gone.
fn conform_exports(symbols: &mut Symbols) {
    let functions = &symbols.functions;
    for variable in &mut symbols.variables {
        let crate::semantic::Scope::Class(class) = variable.scope else {
            variable.export = None;
            continue;
        };
        if let Some(export) = &mut variable.export {
            let here = |id: &SymbolId| {
                let mut all = functions.iter();
                all.any(|held| held.id == *id && held.owner == Some(class))
            };
            let held = &mut export.accessors;
            (held.get, held.set) = (held.get.filter(here), held.set.filter(here));
        }
    }
}

/// Let in every request for a function whose check is gone.
fn conform_checks(symbols: &mut Symbols) {
    let held: Vec<SymbolId> = symbols.functions.iter().map(|held| held.id).collect();
    for function in &mut symbols.functions {
        if let Some(remote) = &mut function.remote {
            remote.check = remote.check.filter(|id| held.contains(id));
        }
    }
}

/// Let go of the beginnings classes give to variables they no longer inherit,
/// or that changed type. Returns how many.
fn conform_starts(symbols: &mut Symbols) -> usize {
    let mut stale: Vec<(SymbolId, SymbolId)> = Vec::new();
    for class in &symbols.classes {
        for (member, value) in &class.defaults {
            if !symbols.starts(class.id, *member, value.data_type()) {
                stale.push((class.id, *member));
            }
        }
    }
    for class in &mut symbols.classes {
        let id = class.id;
        class
            .defaults
            .retain(|(member, _)| !stale.contains(&(id, *member)));
    }
    stale.len()
}

/// Add what the rows of `content` hold that the document no longer admits.
fn lost_cells(
    (before, after): (&Symbols, &Symbols),
    content: &Content,
    (cells, emptied): (&mut Vec<Cell>, &mut usize),
) {
    for row in content.table().into_iter().flat_map(|table| &table.rows) {
        let Literal::Record { of, fields } = &row.value else {
            continue;
        };
        let Literal::Record { fields: kept, .. } = after.conform(&row.value) else {
            continue;
        };
        *emptied += usize::from(!fields.is_empty() && kept.is_empty());
        for (id, value) in fields.iter().filter(|held| !kept.contains(*held)) {
            let owner = before.structure(*of);
            let field = owner.and_then(|held| held.fields.iter().find(|field| field.id == *id));
            cells.push(Cell {
                table: content.name.clone(),
                row: row.name.clone(),
                field: field.map(|field| field.name.clone()).into_iter().collect(),
                value: value.clone(),
            });
        }
    }
}

/// Bring every default of `symbols` in line with the types it declares.
/// Returns how many changed.
fn conform_defaults(
    symbols: &mut Symbols,
    before: &Symbols,
    (cells, emptied): (&mut Vec<Cell>, &mut usize),
) -> usize {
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
    for class in &mut symbols.classes {
        class
            .defaults
            .iter_mut()
            .for_each(|(_, held)| conform(held));
    }
    for function in &mut symbols.functions {
        let ports = function.inputs.iter_mut().chain(&mut function.outputs);
        ports.for_each(|port| conform(&mut port.default));
    }
    for structure in &mut symbols.structures {
        let fields = structure.fields.iter_mut();
        fields.for_each(|field| conform(&mut field.default));
    }
    for content in &mut symbols.contents {
        lost_cells((before, &reference), content, (&mut *cells, &mut *emptied));
        content.values_mut().for_each(&mut conform);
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
