//! Drafts that delete or copy a declaration together with what belongs to it:
//! the members and bodies of a class, the body of a function or macro, and the
//! collapsed graphs inside a body.

use super::overrides::release_overrides;
use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::document::{GraphId, NamedGraph, same_name};
use crate::graph::{GraphError, Pin, SymbolId};
use crate::semantic::{Carries, Content, Scope, Source, Symbols, unqualified};

/// Old and new identities of everything a copy declares.
pub(super) type Renamed = Vec<(SymbolId, SymbolId)>;

pub(super) fn remap(renamed: &Renamed, symbol: SymbolId) -> SymbolId {
    match renamed.iter().find(|(old, _)| *old == symbol) {
        Some((_, new)) => *new,
        None => symbol,
    }
}

fn fresh(draft: &mut Draft, renamed: &mut Renamed, id: SymbolId) -> Result<SymbolId, GraphError> {
    let new = draft.allocate()?;
    renamed.push((id, new));
    Ok(new)
}

impl Draft {
    /// Remove `graph` and, with it, every collapsed graph that came from it.
    pub(super) fn remove_body(&mut self, graph: GraphId) {
        let mut pending = Vec::from([graph]);
        while let Some(graph) = pending.pop() {
            if self.remove.contains(&graph) {
                continue;
            }
            self.remove.push(graph);
            let inside = self.symbols.macros.iter();
            let inside = inside.filter(|item| item.parent == Some(graph));
            pending.extend(inside.map(|item| item.graph));
        }
        let removed = &self.remove;
        let symbols = &mut self.symbols;
        symbols.macros.retain(|item| !removed.contains(&item.graph));
        let functions: Vec<SymbolId> = symbols
            .functions
            .iter()
            .filter(|function| removed.contains(&function.graph))
            .map(|function| function.id)
            .collect();
        symbols
            .functions
            .retain(|function| !functions.contains(&function.id));
        symbols.variables.retain(|variable| match variable.scope {
            Scope::Local(owner) => !functions.contains(&owner),
            _ => true,
        });
    }
}

impl Authoring {
    pub(super) fn delete_declaration(&self, id: SymbolId) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let symbols = &self.symbols;
        if symbols.structure(id).is_some() {
            draft.symbols.structures.retain(|item| item.id != id);
            // A field names the rows of a structure only while it is there.
            for item in &mut draft.symbols.structures {
                item.row_links.retain(|link| link.of != id);
            }
        } else if symbols.enumeration(id).is_some() {
            draft.symbols.enumerations.retain(|item| item.id != id);
        } else if symbols.signal(id).is_some() {
            draft.symbols.signals.retain(|item| item.id != id);
        } else if symbols.content(id).is_some() {
            // The timelines of a widget go with it.
            let contents = &mut draft.symbols.contents;
            contents.retain(|item| item.id != id && item.owner() != Some(id));
        } else if let Some(item) = symbols.expansion(id) {
            draft.remove_body(item.graph);
        } else if let Some(class) = symbols.class(id) {
            self.delete_class(&mut draft, id, class.base);
        } else if symbols.import(id).is_some() || symbols.native(id).is_some() {
            draft.symbols.imports.retain(|item| item.id != id);
            draft.symbols.natives.retain(|item| item.id != id);
            for class in &mut draft.symbols.classes {
                if class.base == Some(id) {
                    class.base = None;
                }
                class.implements.retain(|held| *held != id);
            }
        } else if !self.withdraw(&mut draft, id) {
            return Err(StructureError::MissingSymbol);
        }
        draft.impact.overrides += release_overrides(&mut draft.symbols);
        Ok(draft)
    }

    /// A class takes its members with it. The classes that inherited from it
    /// inherit from what it inherited from.
    fn delete_class(&self, draft: &mut Draft, id: SymbolId, base: Option<SymbolId>) {
        let owned = |symbols: &Symbols, member: SymbolId| {
            let membership = symbols.membership(member);
            membership.is_some_and(|(owner, _)| owner == id)
        };
        let bodies: Vec<GraphId> = self
            .symbols
            .functions
            .iter()
            .filter(|function| function.owner == Some(id))
            .map(|function| function.graph)
            .collect();
        let mut members = bodies.len();
        for graph in bodies {
            draft.remove_body(graph);
        }
        let before = draft.symbols.variables.len() + draft.symbols.signals.len();
        let symbols = &self.symbols;
        draft
            .symbols
            .variables
            .retain(|variable| !owned(symbols, variable.id));
        draft
            .symbols
            .signals
            .retain(|signal| !owned(symbols, signal.id));
        members += before - draft.symbols.variables.len() - draft.symbols.signals.len();
        let before = draft.symbols.contents.len();
        draft
            .symbols
            .contents
            .retain(|held| held.owner() != Some(id));
        members += before - draft.symbols.contents.len();
        draft.impact.members += members;
        draft.symbols.classes.retain(|class| class.id != id);
        for class in &mut draft.symbols.classes {
            if class.base == Some(id) {
                class.base = base;
            }
            class.implements.retain(|held| *held != id);
        }
    }

    pub(super) fn duplicate_declaration(&self, id: SymbolId) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let mut renamed = Renamed::new();
        let symbols = &self.symbols;
        // A copy of a table of another document would hold none of its rows.
        let table = symbols.content(id).and_then(Content::table);
        let foreign = table.is_some_and(|held| !held.source.is_here());
        if foreign || symbols.source(id).is_some_and(Source::is_engine) {
            return Err(StructureError::DeclaredElsewhere);
        }
        let copy_of = |name: &str| {
            let mut base = String::from(name);
            base.push_str("_copy");
            self.free_symbol_name(&base)
        };
        let copy = if let Some(source) = symbols.structure(id) {
            let mut copy = source.clone();
            copy.id = fresh(&mut draft, &mut renamed, id)?;
            copy.name = copy_of(&source.name);
            copy.version = 1;
            copy.source = Source::Here;
            for field in &mut copy.fields {
                field.id = fresh(&mut draft, &mut renamed, field.id)?;
            }
            for field in &mut copy.fields {
                field.default = field.default.renamed(&|symbol| remap(&renamed, symbol));
            }
            for link in &mut copy.row_links {
                link.field = remap(&renamed, link.field);
                link.of = remap(&renamed, link.of);
            }
            copy.row_links.sort_unstable_by_key(|link| link.field);
            let new = copy.id;
            draft.symbols.structures.push(copy);
            new
        } else if let Some(source) = symbols.enumeration(id) {
            let mut copy = source.clone();
            copy.id = fresh(&mut draft, &mut renamed, id)?;
            copy.name = copy_of(&source.name);
            copy.source = Source::Here;
            for case in &mut copy.cases {
                case.id = draft.allocate()?;
            }
            let new = copy.id;
            draft.symbols.enumerations.push(copy);
            new
        } else if let Some(source) = symbols.signal(id) {
            let mut copy = source.clone();
            copy.id = fresh(&mut draft, &mut renamed, id)?;
            copy.name = copy_of(&source.name);
            for port in &mut copy.parameters {
                port.id = draft.allocate()?;
            }
            let new = copy.id;
            draft.symbols.signals.push(copy);
            new
        } else if let Some(source) = symbols.content(id) {
            let mut copy = source.clone();
            copy.id = fresh(&mut draft, &mut renamed, id)?;
            copy.name = copy_of(&source.name);
            copy.renumber();
            let new = copy.id;
            draft.symbols.contents.push(copy);
            // The timelines of a widget are copied with it.
            for held in symbols.contents.iter().filter(|c| c.owner() == Some(id)) {
                let mut member = held.clone();
                member.id = fresh(&mut draft, &mut renamed, held.id)?;
                member.renamed(&|symbol| remap(&renamed, symbol));
                draft.symbols.contents.push(member);
            }
            new
        } else if let Some(source) = symbols.expansion(id) {
            let name = self.name(source.graph).ok_or(GraphError::StaleRevision)?;
            let name = copy_of(name);
            let graph = self.copy_body(&mut draft, &mut renamed, source.graph, name, None)?;
            draft.outcome.graph = Some(graph);
            remap(&renamed, id)
        } else if symbols.class(id).is_some() {
            self.duplicate_class(&mut draft, &mut renamed, id)?
        } else {
            return Err(StructureError::MissingSymbol);
        };
        draft.outcome.symbol = Some(copy);
        Ok(draft)
    }

    /// A copy owns new identities for the class, its members and everything
    /// inside their bodies. References to declarations outside it stay.
    fn duplicate_class(
        &self,
        draft: &mut Draft,
        renamed: &mut Renamed,
        id: SymbolId,
    ) -> Result<SymbolId, StructureError> {
        let symbols = &self.symbols;
        let source = symbols.class(id).ok_or(StructureError::MissingSymbol)?;
        let mut copy = source.clone();
        copy.id = fresh(draft, renamed, id)?;
        let mut base = String::from(&*source.name);
        base.push_str("_copy");
        copy.name = self.free_symbol_name(&base);
        let owner = copy.id;
        let class_name = copy.name.clone();
        draft.symbols.classes.push(copy);
        // Members are declared first, so every body is copied with the
        // identities of all of them already known.
        let members = symbols.variables.iter();
        for variable in members.filter(|item| item.scope == Scope::Class(id)) {
            let mut member = variable.clone();
            member.id = fresh(draft, renamed, variable.id)?;
            member.scope = Scope::Class(owner);
            draft.symbols.variables.push(member);
        }
        for signal in symbols.signals.iter().filter(|s| s.owner == Some(id)) {
            let mut member = signal.clone();
            member.id = fresh(draft, renamed, signal.id)?;
            member.owner = Some(owner);
            for port in &mut member.parameters {
                port.id = fresh(draft, renamed, port.id)?;
            }
            draft.symbols.signals.push(member);
        }
        for held in symbols.contents.iter().filter(|c| c.owner() == Some(id)) {
            let mut member = held.clone();
            member.id = fresh(draft, renamed, held.id)?;
            member.renamed(&|symbol| remap(renamed, symbol));
            draft.symbols.contents.push(member);
        }
        let mut bodies = Vec::new();
        for function in symbols.functions.iter().filter(|f| f.owner == Some(id)) {
            fresh(draft, renamed, function.id)?;
            bodies.push(function.graph);
        }
        for graph in bodies {
            let body = self.name(graph).ok_or(GraphError::StaleRevision)?;
            let mut name = String::from(&*class_name);
            name.push('.');
            name.push_str(unqualified(body));
            self.copy_body(draft, renamed, graph, name.into(), None)?;
        }
        let bodies = draft.symbols.functions.iter_mut();
        for body in bodies.filter(|item| item.owner == Some(owner)) {
            if let Some(remote) = &mut body.remote {
                remote.check = remote.check.map(|id| remap(renamed, id));
            }
        }
        let members = draft.symbols.variables.iter_mut();
        for member in members.filter(|item| item.scope == Scope::Class(owner)) {
            if let Some(export) = &mut member.export {
                let held = &mut export.accessors;
                let own = |id| remap(renamed, id);
                (held.get, held.set) = (held.get.map(own), held.set.map(own));
            }
        }
        Ok(owner)
    }

    /// A graph name that neither the document nor the draft uses yet.
    pub(super) fn free_body_name(&self, draft: &Draft, base: &str) -> Box<str> {
        let taken = |name: &str| {
            let existing = self.slots.iter().any(|slot| same_name(&slot.name, name));
            let drafted = draft.insert.iter();
            existing
                || drafted
                    .map(|(_, named)| &named.name)
                    .any(|n| same_name(n, name))
        };
        let mut name: String = base.chars().take(70).collect();
        let stem = name.len();
        let mut number: u32 = 2;
        while taken(&name) {
            name.truncate(stem);
            name.push(' ');
            name.push_str(&number.to_string());
            number = number.saturating_add(1);
        }
        name.into()
    }

    /// Draft a copy of the body `graph` under `name`, together with the
    /// declaration it is the body of, its locals and the collapsed graphs
    /// inside it. `parent` is the new owner of a collapsed copy.
    pub(super) fn copy_body(
        &self,
        draft: &mut Draft,
        renamed: &mut Renamed,
        graph: GraphId,
        name: Box<str>,
        parent: Option<GraphId>,
    ) -> Result<GraphId, StructureError> {
        let index = self.index(graph)?;
        let slot = self.slots.get(index).ok_or(GraphError::StaleRevision)?;
        let symbols = &self.symbols;
        let copy = draft.allocate_graph()?;
        let known = |renamed: &Renamed, id: SymbolId| {
            let found = renamed.iter().find(|(old, _)| *old == id);
            found.map(|(_, new)| *new)
        };
        if let Some(source) = symbols.function_of(graph) {
            let id = match known(renamed, source.id) {
                Some(id) => id,
                None => fresh(draft, renamed, source.id)?,
            };
            let mut function = source.clone();
            function.id = id;
            function.graph = copy;
            function.owner = function.owner.map(|owner| remap(renamed, owner));
            for port in function.inputs.iter_mut().chain(&mut function.outputs) {
                port.id = fresh(draft, renamed, port.id)?;
            }
            draft.symbols.functions.push(function);
            draft.symbols.functions.sort_by_key(|function| function.id);
            for local in symbols.locals(source.id) {
                let mut variable = local.clone();
                variable.id = fresh(draft, renamed, local.id)?;
                variable.scope = Scope::Local(id);
                draft.symbols.variables.push(variable);
            }
        } else if let Some(source) = symbols.macro_of(graph) {
            let mut item = source.clone();
            item.id = fresh(draft, renamed, source.id)?;
            item.graph = copy;
            item.source = Source::Here;
            item.parent = parent.or(source.parent);
            for tunnel in item.inputs.iter_mut().chain(&mut item.outputs) {
                tunnel.id = fresh(draft, renamed, tunnel.id)?;
                if let Carries::Data(value) = &mut tunnel.carries {
                    *value = value.renamed(&|symbol| remap(renamed, symbol));
                }
            }
            draft.symbols.macros.push(item);
        }
        let inside = symbols.macros.iter();
        for nested in inside.filter(|item| item.parent == Some(graph)) {
            let base = self.name(nested.graph).ok_or(GraphError::StaleRevision)?;
            let base = self.free_body_name(draft, base);
            self.copy_body(draft, renamed, nested.graph, base, Some(copy))?;
        }
        let mut data = slot.session.snapshot()?;
        let rename = |symbol: SymbolId| remap(renamed, symbol);
        for node in &mut data.nodes {
            node.rename(&rename);
        }
        let port = |pin: Pin| match pin {
            Pin::Port(symbol) => Pin::Port(remap(renamed, symbol)),
            other => other,
        };
        for edge in &mut data.edges {
            edge.from.1 = port(edge.from.1);
            edge.to.1 = port(edge.to.1);
        }
        let named = NamedGraph {
            id: copy,
            name,
            data,
        };
        draft.insert.push((index + 1 + draft.insert.len(), named));
        Ok(copy)
    }

    pub(super) fn delete_function(&self, id: SymbolId) -> Result<Draft, StructureError> {
        let function = self
            .symbols
            .function(id)
            .ok_or(StructureError::MissingSymbol)?;
        let mut draft = self.draft();
        draft.remove_body(function.graph);
        draft.impact.overrides += release_overrides(&mut draft.symbols);
        Ok(draft)
    }

    /// A copy owns new identities for itself, its ports, its locals and the
    /// collapsed graphs in its body. Calls to other functions keep their
    /// target.
    pub(super) fn duplicate_function(&self, id: SymbolId) -> Result<Draft, StructureError> {
        let source = self
            .symbols
            .function(id)
            .ok_or(StructureError::MissingSymbol)?;
        let body = self.name(source.graph).ok_or(GraphError::StaleRevision)?;
        let mut base = String::from(unqualified(body));
        base.push_str("_copy");
        let free = self.free_symbol_name(&base);
        let owner = source.owner.and_then(|owner| self.symbols.class(owner));
        let name: Box<str> = match owner {
            Some(class) => {
                let mut qualified = String::from(&*class.name);
                qualified.push('.');
                qualified.push_str(&free);
                qualified.into()
            }
            None => free,
        };
        let mut draft = self.draft();
        let mut renamed = Renamed::new();
        let graph = self.copy_body(&mut draft, &mut renamed, source.graph, name, None)?;
        let copy = remap(&renamed, id);
        // The copy is a function of its own; it replaces nothing.
        for function in &mut draft.symbols.functions {
            if function.id == copy {
                function.overrides = None;
            }
        }
        draft.outcome.symbol = Some(copy);
        draft.outcome.graph = Some(graph);
        Ok(draft)
    }
}
