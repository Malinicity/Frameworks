//! What a declaration cannot be admitted without. Admission checks this list
//! and a merge asks and prunes by it, so neither knows of a need the other
//! does not.

use super::{SymbolError, Symbols};
use crate::document::GraphId;
use crate::graph::{DataType, Literal, SymbolId};
use crate::semantic::{ClassSort, NativeSort, Scope, Visibility};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Need<'a> {
    /// The graph that holds its body.
    Graph(GraphId),
    /// The class it is a member of.
    Class(SymbolId),
    /// The class or the widget that a timeline belongs to.
    Keeper(SymbolId),
    /// The function it is a local of.
    Function(SymbolId),
    /// The function it replaces.
    Overridden(SymbolId),
    /// What a class inherits from.
    Base(SymbolId),
    /// An interface a class has.
    Interface(SymbolId),
    /// A variable a class starts its own way, with a value of this type.
    Start {
        class: SymbolId,
        member: SymbolId,
        ty: DataType,
    },
    /// A value, whose cases and fields its types must have.
    Value(&'a Literal),
}

impl Need<'_> {
    /// Whether the declaration it names, changed to what `changed` holds
    /// alone, still serves. Only what can stop serving while it stays
    /// declared is asked.
    pub(crate) fn survives(self, changed: &Symbols) -> bool {
        match self {
            Self::Overridden(target) => changed.purity(target).is_some(),
            Self::Start { member, ty, .. } => {
                let held = changed.variable(member);
                let private = held.is_some_and(|held| held.visibility == Visibility::Private);
                !private && changed.variable_type(member) == Some(ty)
            }
            // A base or an interface can stay declared and stop being one.
            Self::Base(_) | Self::Interface(_) | Self::Value(_) => {
                changed.meet(self, |_| false).is_ok()
            }
            _ => true,
        }
    }
}

impl Symbols {
    /// Every need of every declaration, with the declaration that has it.
    pub(crate) fn each_need<'a>(&'a self, mut visit: impl FnMut(SymbolId, Need<'a>)) {
        for function in &self.functions {
            visit(function.id, Need::Graph(function.graph));
            if let Some(owner) = function.owner {
                visit(function.id, Need::Class(owner));
            }
            if let Some(target) = function.overrides {
                visit(function.id, Need::Overridden(target));
            }
        }
        for item in &self.macros {
            visit(item.id, Need::Graph(item.graph));
        }
        for variable in &self.variables {
            match variable.scope {
                Scope::Member => {}
                Scope::Local(owner) => visit(variable.id, Need::Function(owner)),
                Scope::Class(owner) => visit(variable.id, Need::Class(owner)),
            }
        }
        for signal in &self.signals {
            if let Some(owner) = signal.owner {
                visit(signal.id, Need::Class(owner));
            }
        }
        for held in &self.contents {
            if let Some(owner) = held.owner() {
                visit(held.id, Need::Keeper(owner));
            }
        }
        for class in &self.classes {
            if let Some(base) = class.base {
                visit(class.id, Need::Base(base));
            }
            for interface in &class.implements {
                visit(class.id, Need::Interface(*interface));
            }
            for (member, value) in &class.defaults {
                let (member, ty) = (*member, value.data_type());
                let class = class.id;
                visit(class, Need::Start { class, member, ty });
            }
        }
        let rows = self.contents.iter();
        let rows = rows.flat_map(|held| held.values().map(|value| (held.id, value)));
        for (holder, value) in self.held_defaults().chain(rows) {
            visit(holder, Need::Value(value));
        }
    }

    /// Whether `need` is met by these declarations and the graphs `has_graph`
    /// knows.
    pub(crate) fn meet(
        &self,
        need: Need<'_>,
        has_graph: impl Fn(GraphId) -> bool,
    ) -> Result<(), SymbolError> {
        let met = |met: bool, error: SymbolError| if met { Ok(()) } else { Err(error) };
        match need {
            Need::Graph(graph) => met(has_graph(graph), SymbolError::MissingGraph),
            Need::Class(id) => met(self.class(id).is_some(), SymbolError::MissingClass),
            Need::Keeper(id) => {
                let widget = self.content(id).and_then(|held| held.widget());
                let found = widget.is_some() || self.class(id).is_some();
                met(found, SymbolError::MissingClass)
            }
            Need::Function(id) => met(self.function(id).is_some(), SymbolError::MissingFunction),
            Need::Overridden(id) => met(self.purity(id).is_some(), SymbolError::MissingOverridden),
            Need::Base(id) => {
                let native = self.native(id);
                let native = native.is_some_and(|item| matches!(item.sort, NativeSort::Class));
                let import = self.import(id).is_some_and(|held| held.symbol.is_some());
                let known = self.class(id).is_some() || import || native;
                met(known, SymbolError::MissingBase)
            }
            Need::Interface(id) => {
                let known = match self.class(id) {
                    Some(held) => held.sort == ClassSort::Interface,
                    None => self.import(id).is_some_and(|held| held.symbol.is_some()),
                };
                met(known, SymbolError::InvalidInterface)
            }
            Need::Start { class, member, ty } => {
                met(self.starts(class, member, ty), SymbolError::InvalidStart)
            }
            Need::Value(value) => self.admit_value(value),
        }
    }

    /// Everything but the values, which are checked with their types.
    pub(super) fn admit_needs(
        &self,
        has_graph: impl Fn(GraphId) -> bool,
    ) -> Result<(), SymbolError> {
        let mut found = Ok(());
        self.each_need(|_, need| {
            if found.is_ok() && !matches!(need, Need::Value(_)) {
                found = self.meet(need, &has_graph);
            }
        });
        found
    }

    pub(super) fn admit_types(&self, next_symbol: u32) -> Result<(), SymbolError> {
        let mut found = Ok(());
        self.each_need(|_, need| {
            if let Need::Value(value) = need
                && found.is_ok()
            {
                found = self
                    .admit_type(value.data_type(), next_symbol)
                    .and_then(|()| self.admit_value(value));
            }
        });
        found
    }
}
