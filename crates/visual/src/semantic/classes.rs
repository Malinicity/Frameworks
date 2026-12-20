//! Inheritance and access between classes, resolved statically.

use super::{Scope, Symbols, Visibility};
use crate::document::GraphId;
use crate::graph::{DataType, Literal, SymbolId};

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

    /// Whether `class` is `ancestor`, inherits from it or, where that is an
    /// interface, has it.
    pub fn inherits(&self, class: SymbolId, ancestor: SymbolId) -> bool {
        let mut current = Some(class);
        for _ in 0..=self.classes.len() + self.imports.len() + self.natives.len() {
            match current {
                Some(found) if found == ancestor => return true,
                Some(found) if self.interfaces(found).contains(&ancestor) => return true,
                Some(found) => current = self.superclass(found),
                None => return false,
            }
        }
        false
    }

    /// Whether an instance of `class` can start with a value of type `ty` in
    /// `member`, a variable it inherits and can see.
    pub fn starts(&self, class: SymbolId, member: SymbolId, ty: DataType) -> bool {
        let inherited = self.membership(member).is_some_and(|(owner, seen)| {
            owner != class && seen != Visibility::Private && self.inherits(class, owner)
        });
        inherited && self.native_member(member).is_none() && self.variable_type(member) == Some(ty)
    }

    /// What an instance of `class` starts with in `member`, as far as this
    /// document says.
    pub fn start(&self, class: SymbolId, member: SymbolId) -> Option<&Literal> {
        let given = self.lineage(class).find_map(|step| {
            let mut starts = self.class(step)?.defaults.iter();
            Some(&starts.find(|(id, _)| *id == member)?.1)
        });
        given.or_else(|| match self.variable(member) {
            Some(variable) => Some(&variable.default),
            None => self.shape(member)?.1.value(),
        })
    }

    /// The variables `class` inherits of the project and may start otherwise,
    /// each with its name.
    pub fn inherited_variables(&self, class: SymbolId) -> Vec<(SymbolId, &str)> {
        let declared = self.variables.iter().map(|held| (held.id, &*held.name));
        let members = self.imports.iter().flat_map(|import| &import.members);
        let taken = members.map(|held| (held.id, &*held.name));
        let all = declared.chain(taken);
        let starts = |id| {
            let ty = self.variable_type(id);
            ty.is_some_and(|ty| self.starts(class, id, ty))
        };
        all.filter(|(id, _)| starts(*id)).collect()
    }

    /// The widest class the document knows that `class` inherits from.
    pub fn widest(&self, class: SymbolId) -> Option<SymbolId> {
        let mut found = None;
        let mut next = self.superclass(class);
        for _ in 0..=self.classes.len() + self.imports.len() + self.natives.len() {
            let Some(id) = next else { break };
            found = Some(id);
            next = self.superclass(id);
        }
        found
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
    /// Why the variable or function `id` should not be used any more, if its
    /// author said so.
    pub fn deprecation(&self, id: SymbolId) -> Option<&str> {
        match self.variable(id) {
            Some(variable) => variable.deprecated.as_deref(),
            None => self.function(id)?.deprecated.as_deref(),
        }
    }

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
        if let Some((import, member)) = self.taken(id) {
            // A function that belongs to no class needs no object.
            import.symbol?;
            return Some((import.id, member.visibility));
        }
        let (native, member) = self.native_member(id)?;
        let owned =
            member.needs_instance() && matches!(native.instance(), Some(DataType::Object(_)));
        owned.then_some((native.id, Visibility::Public))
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
