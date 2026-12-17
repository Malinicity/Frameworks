//! Inheritance and access between classes, resolved statically.

use super::{Scope, Symbols, Visibility};
use crate::document::GraphId;
use crate::graph::SymbolId;

/// The name a graph contributes as a declaration: the body of a class function
/// is named `Class.function`.
pub fn unqualified(graph_name: &str) -> &str {
    match graph_name.rsplit_once('.') {
        Some((_, name)) => name,
        None => graph_name,
    }
}

impl Symbols {
    /// The declared classes from `class` to its root, `class` first. Stops at
    /// an import, and after as many steps as there are classes.
    pub fn lineage(&self, class: SymbolId) -> impl Iterator<Item = SymbolId> + '_ {
        let mut next = Some(class);
        let mut left = self.classes.len();
        std::iter::from_fn(move || {
            let current = self.class(next?)?;
            left = left.checked_sub(1)?;
            next = current.base;
            Some(current.id)
        })
    }

    /// Whether `class` is `ancestor` or inherits from it.
    pub fn inherits(&self, class: SymbolId, ancestor: SymbolId) -> bool {
        let mut current = Some(class);
        for _ in 0..=self.classes.len() + self.imports.len() {
            match current {
                Some(found) if found == ancestor => return true,
                Some(found) => current = self.superclass(found),
                None => return false,
            }
        }
        false
    }

    /// The graph whose scope code in `graph` belongs to. A collapsed graph
    /// belongs where the graph it came from belongs.
    pub fn home(&self, graph: GraphId) -> GraphId {
        let mut current = graph;
        for _ in 0..self.macros.len() {
            match self.macro_of(current).and_then(|item| item.parent) {
                Some(parent) => current = parent,
                None => break,
            }
        }
        current
    }

    /// The class whose members code in `graph` acts as, if any.
    pub fn context(&self, graph: GraphId) -> Option<SymbolId> {
        self.function_of(self.home(graph))?.owner
    }

    /// The owner and visibility of a member declaration. `None` for anything
    /// that is not a member of a class.
    pub fn membership(&self, id: SymbolId) -> Option<(SymbolId, Visibility)> {
        if let Some(variable) = self.variable(id) {
            return match variable.scope {
                Scope::Class(owner) => Some((owner, variable.visibility)),
                Scope::Member | Scope::Local(_) => None,
            };
        }
        if let Some(function) = self.function(id) {
            return Some((function.owner?, function.visibility));
        }
        if let Some(signal) = self.signal(id) {
            return Some((signal.owner?, signal.visibility));
        }
        let (import, member) = self.taken(id)?;
        Some((import.id, member.visibility))
    }

    /// Whether code in `graph` may use the declaration `id`, as far as class
    /// visibility is concerned.
    pub fn accessible(&self, id: SymbolId, graph: GraphId) -> bool {
        let Some((owner, visibility)) = self.membership(id) else {
            return true;
        };
        let context = self.context(graph);
        match visibility {
            Visibility::Public => true,
            Visibility::Private => context == Some(owner),
            Visibility::Protected => context.is_some_and(|class| self.inherits(class, owner)),
        }
    }
}
