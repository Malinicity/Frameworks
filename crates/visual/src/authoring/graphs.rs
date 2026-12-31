//! Creating, naming, copying and removing the graphs of a document.

use super::history::Change;
use super::named::{Renaming, follow_cells};
use super::{Authoring, HISTORY_RESERVE, NODE_RESERVE, Refactor, Slot, StructureError};
use crate::document::{GraphId, MAX_GRAPHS, same_name, valid_graph_name};
use crate::graph::{GraphError, Session};

/// `base` cut to leave room for any number `free_name` may put after it.
fn stem_of(base: &str) -> String {
    // A space and the digits of the last number tried.
    const SUFFIX: usize = 2 + (MAX_GRAPHS + 2).ilog10() as usize;
    let mut stem: String = base.chars().take(80 - SUFFIX).collect();
    stem.truncate(stem.trim_end().len());
    stem
}

impl Authoring {
    /// Whether `name` is free for a new graph, or for `renaming`.
    pub fn admit_name(&self, name: &str, renaming: Option<GraphId>) -> Result<(), StructureError> {
        if !valid_graph_name(name) {
            return Err(StructureError::InvalidName);
        }
        let taken = self
            .slots
            .iter()
            .any(|slot| Some(slot.id) != renaming && same_name(&slot.name, name));
        if taken {
            return Err(StructureError::NameTaken);
        }
        Ok(())
    }

    /// A free name for a new graph: `base`, then `base 2`, `base 3`, and so on.
    pub fn free_name(&self, base: &str) -> String {
        let mut name = stem_of(base);
        let stem = name.len();
        for number in 2..=MAX_GRAPHS + 2 {
            if self.admit_name(&name, None).is_ok() {
                break;
            }
            name.truncate(stem);
            name.push(' ');
            name.push_str(&number.to_string());
        }
        name
    }

    pub fn create_graph(&mut self, name: &str) -> Result<GraphId, StructureError> {
        self.admit_name(name, None)?;
        let session = Session::new(NODE_RESERVE, HISTORY_RESERVE)?;
        self.insert_graph(self.slots.len(), name.into(), session)
    }

    /// Copy a graph under a new identity, without history. The body of a
    /// function is copied together with its declaration.
    pub fn duplicate_graph(&mut self, source: GraphId) -> Result<GraphId, StructureError> {
        let body = match self.symbols.function_of(source) {
            Some(function) => Some(Refactor::DuplicateFunction(function.id)),
            None => self
                .symbols
                .macro_of(source)
                .map(|item| Refactor::Duplicate(item.id)),
        };
        if let Some(refactor) = body {
            let plan = self.plan(&refactor)?;
            let outcome = self.commit(plan)?;
            return outcome
                .graph
                .ok_or(StructureError::Graph(GraphError::StaleRevision));
        }
        let index = self.index(source)?;
        let slot = self.slots.get(index).ok_or(GraphError::StaleRevision)?;
        let data = slot.session.snapshot()?;
        let symbols = &self.symbols;
        let resolve = |kind| symbols.contract(kind, |id| self.name(id));
        let nominals = symbols.nominals();
        let session =
            Session::restore_with(&data, NODE_RESERVE, HISTORY_RESERVE, resolve, &nominals)
                .map_err(|_| GraphError::Capacity)?;
        let mut base: String = slot.name.chars().take(70).collect();
        base.truncate(base.trim_end().len());
        base.push_str(" copy");
        let name = self.free_name(&base);
        self.admit_name(&name, None)?;
        self.insert_graph(index + 1, name.into_boxed_str(), session)
    }

    fn insert_graph(
        &mut self,
        index: usize,
        name: Box<str>,
        session: Session,
    ) -> Result<GraphId, StructureError> {
        if self.slots.len() >= MAX_GRAPHS {
            return Err(StructureError::TooManyGraphs);
        }
        let next = self
            .next_graph
            .checked_add(1)
            .ok_or(GraphError::Exhausted)?;
        let after = self.prepare_step()?;
        self.slots
            .try_reserve(1)
            .map_err(|_| GraphError::Capacity)?;
        let id = GraphId::new(self.next_graph);
        self.slots.insert(index, Slot { id, name, session });
        self.next_graph = next;
        let changes = Vec::from([Change::Presence {
            index,
            graph: id,
            absent: None,
        }]);
        self.push(changes, Vec::new(), None, after);
        self.refresh();
        Ok(id)
    }

    /// Rename a graph. The name of a function body is the function's name, so
    /// it must remain a free identifier, and calls show the new name at once.
    pub fn rename_graph(&mut self, graph: GraphId, name: &str) -> Result<(), StructureError> {
        let index = self.index(graph)?;
        if self.is_borrowed(graph) {
            return Err(StructureError::DeclaredElsewhere);
        }
        self.admit_name(name, Some(graph))?;
        self.symbols.admit(
            |id| {
                if id == graph {
                    Some(name)
                } else {
                    self.name(id)
                }
            },
            self.next_symbol,
        )?;
        let after = self.prepare_step()?;
        // The rows that name a function of the document go on naming it.
        let function = self.symbols.function_of(graph);
        let followed = function
            .and_then(|function| self.called(function.id))
            .and_then(|(subject, old)| {
                let mut symbols = self.symbols.clone();
                let calculations = &Default::default();
                let renaming = Renaming {
                    subject,
                    old,
                    new: name,
                    calculations,
                };
                follow_cells(&self.symbols, &mut symbols.contents, &renaming).then_some(symbols)
            });
        let slot = self.slots.get_mut(index).ok_or(GraphError::StaleRevision)?;
        if &*slot.name == name {
            return Err(GraphError::NoChange.into());
        }
        let other = std::mem::replace(&mut slot.name, name.into());
        let changes = Vec::from([Change::Name { graph, other }]);
        let before = followed.map(|symbols| std::mem::replace(&mut self.symbols, symbols));
        self.push(changes, Vec::new(), before, after);
        self.refresh();
        Ok(())
    }

    pub fn delete_graph(&mut self, graph: GraphId) -> Result<(), StructureError> {
        let index = self.index(graph)?;
        if self.symbols.function_of(graph).is_some() {
            return Err(StructureError::FunctionGraph);
        }
        if self.symbols.macro_of(graph).is_some() {
            return Err(StructureError::MacroGraph);
        }
        let collapsed = self.symbols.macros.iter();
        if collapsed.into_iter().any(|item| item.parent == Some(graph)) {
            return Err(StructureError::OwnsCollapsed);
        }
        if self.slots.len() == 1 {
            return Err(StructureError::LastGraph);
        }
        let after = self.prepare_step()?;
        let absent = Some(Box::new(self.slots.remove(index)));
        let changes = Vec::from([Change::Presence {
            index,
            graph,
            absent,
        }]);
        self.push(changes, Vec::new(), None, after);
        Ok(())
    }

    pub(super) fn index(&self, graph: GraphId) -> Result<usize, GraphError> {
        self.slots
            .iter()
            .position(|slot| slot.id == graph)
            .ok_or(GraphError::StaleRevision)
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_GRAPHS, stem_of, valid_graph_name};

    #[test]
    fn a_long_name_keeps_room_for_the_last_number() {
        let last = (MAX_GRAPHS + 2).to_string();
        let name = [&stem_of(&"a".repeat(80)), " ", &last].concat();
        assert!(valid_graph_name(&name), "{name}");
    }
}
