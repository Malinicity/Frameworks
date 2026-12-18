//! What the document declares, as Explorer rows and as Palette entries.

use super::{act, catalog_item, contains_ascii, flat_owned, indented, labelled, muted, owner};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::symbols::Group;
use crate::studio::view::flat;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::{column, container};
use visual::authoring::Authoring;
use visual::graph::{DataType, Element as Item, Key, Kind, Operation, SymbolId};
use visual::semantic::{Scope, Shape, Symbols, Variable};

impl Studio {
    fn authoring(&self) -> Option<&Authoring> {
        Some(self.workspace.document()?.authoring())
    }

    /// Variables that the graph in front can use: members, then its locals.
    fn visible_variables(&self) -> impl Iterator<Item = &Variable> {
        let owner = owner(self);
        let graph = self.workspace.active.graph();
        let symbols = self.authoring().map(Authoring::symbols);
        symbols.into_iter().flat_map(move |symbols| {
            let visible = move |variable: &&Variable| match variable.scope {
                Scope::Member => true,
                Scope::Local(function) => Some(function) == owner,
                Scope::Class(_) => symbols.accessible(variable.id, graph),
            };
            symbols.variables.iter().filter(visible)
        })
    }

    pub(in crate::studio::view::panels) fn declared_count(&self, group: Group) -> Option<usize> {
        let symbols = self.authoring().map(Authoring::symbols);
        match group {
            Group::Graphs => {
                let documents = self.workspace.documents().iter();
                Some(documents.map(|document| document.graphs().count()).sum())
            }
            Group::Functions => {
                let symbols = symbols?;
                Some(symbols.functions.len() + symbols.macros.len())
            }
            Group::Variables => Some(self.visible_variables().count()),
            Group::Signals => Some(symbols?.signals.len()),
            Group::Types => {
                let symbols = symbols?;
                let nominal = symbols.structures.len() + symbols.enumerations.len();
                Some(nominal + symbols.classes.len() + symbols.imports.len())
            }
            Group::Modules => None,
        }
    }

    /// The rows under one heading of the Explorer other than Graphs.
    pub(in crate::studio::view::panels) fn declared_entries(
        &self,
        group: Group,
    ) -> Element<'_, Message> {
        let mut rows = column![].spacing(1);
        let Some(authoring) = self.authoring() else {
            return rows.into();
        };
        let symbols = authoring.symbols();
        let selected = self.declarations.selected();
        let mut declared: Vec<(String, SymbolId)> = Vec::new();
        let mut create: Vec<(&'static str, NewSymbol)> = Vec::new();
        let suffixed = |name: &str, suffix: &str| labelled(name, suffix);
        match group {
            Group::Functions => {
                for function in &symbols.functions {
                    if let Some(name) = authoring.name(function.graph) {
                        declared.push((String::from(name), function.id));
                    }
                }
                for item in &symbols.macros {
                    if let Some(name) = authoring.name(item.graph) {
                        let suffix = if item.parent.is_some() {
                            "  · collapsed"
                        } else {
                            "  · macro"
                        };
                        declared.push((suffixed(name, suffix), item.id));
                    }
                }
                create.push(("+  New function", NewSymbol::Function));
                create.push(("+  New macro", NewSymbol::Macro));
            }
            Group::Variables => {
                for variable in self.visible_variables() {
                    let mut label = labelled(&variable.name, " : ");
                    label.push_str(&symbols.type_name(variable.ty()));
                    if matches!(variable.scope, Scope::Local(_)) {
                        label.push_str("  · local");
                    }
                    declared.push((label, variable.id));
                }
                create.push(("+  New variable", NewSymbol::Member));
                if let Some(function) = owner(self) {
                    create.push(("+  New local variable", NewSymbol::Local(function)));
                }
            }
            Group::Signals => {
                for signal in &symbols.signals {
                    declared.push((String::from(&*signal.name), signal.id));
                }
                create.push(("+  New signal", NewSymbol::Signal(None)));
            }
            Group::Types => {
                for item in &symbols.structures {
                    declared.push((suffixed(&item.name, "  · structure"), item.id));
                }
                for item in &symbols.enumerations {
                    declared.push((suffixed(&item.name, "  · enumeration"), item.id));
                }
                for item in &symbols.classes {
                    declared.push((suffixed(&item.name, "  · class"), item.id));
                }
                for item in &symbols.imports {
                    declared.push((suffixed(&item.name, "  · imported"), item.id));
                }
                create.push(("+  New structure", NewSymbol::Structure));
                create.push(("+  New enumeration", NewSymbol::Enumeration));
                create.push(("+  New class", NewSymbol::Class));
            }
            Group::Modules => {
                rows = rows.push(indented(
                    container(muted("Not available in this version")).padding([5, 8]),
                ));
            }
            Group::Graphs => {}
        }
        for (label, id) in declared {
            if contains_ascii(&label, &self.search) {
                let entry = flat_owned(label, act(Act::Select(id)), selected == Some(id));
                rows = rows.push(indented(entry));
            }
        }
        for (label, kind) in create {
            rows = rows.push(indented(flat(label, Some(act(Act::Create(kind))), false)));
        }
        if group == Group::Types {
            for (label, document, class) in self.importable() {
                let import = act(Act::Import(document, class));
                rows = rows.push(indented(flat_owned(label, import, false)));
            }
        }
        rows.into()
    }

    /// Palette entries for what the document declares, as usable from the
    /// graph in front.
    pub(in crate::studio::view::panels) fn declared_catalog(
        &self,
        add: bool,
    ) -> Element<'_, Message> {
        let mut items = column![].spacing(4);
        let Some(authoring) = self.authoring() else {
            return items.into();
        };
        let graph = self.workspace.active.graph();
        for (label, kind) in self.declared_kinds(authoring) {
            let searched = contains_ascii(&label, &self.search)
                || contains_ascii(kind.category(), &self.search);
            if searched && authoring.symbols().visible(kind, graph).is_ok() {
                items = items.push(catalog_item(
                    label,
                    kind.category(),
                    add.then_some(Message::Add(kind)),
                ));
            }
        }
        items.into()
    }

    pub(in crate::studio) fn declared_kinds(&self, authoring: &Authoring) -> Vec<(String, Kind)> {
        let symbols = authoring.symbols();
        let mut kinds = Vec::new();
        for variable in self.visible_variables() {
            kinds.push((labelled("Get ", &variable.name), Kind::Get(variable.id)));
            kinds.push((labelled("Set ", &variable.name), Kind::Set(variable.id)));
        }
        for function in &symbols.functions {
            let Some(name) = authoring.name(function.graph) else {
                continue;
            };
            kinds.push((labelled("Call ", name), Kind::Call(function.id)));
            kinds.push((labelled("Return from ", name), Kind::Return(function.id)));
        }
        for item in &symbols.structures {
            kinds.push((labelled("Make ", &item.name), Kind::Make(item.id)));
            kinds.push((labelled("Break ", &item.name), Kind::Break(item.id)));
            for field in &item.fields {
                let mut path = labelled(&item.name, ".");
                path.push_str(&field.name);
                kinds.push((labelled("Get ", &path), Kind::Field(field.id)));
                kinds.push((labelled("With ", &path), Kind::With(field.id)));
            }
        }
        for item in &symbols.enumerations {
            kinds.push((labelled("Switch on ", &item.name), Kind::Switch(item.id)));
            kinds.push((labelled("Equal ", &item.name), Kind::Equal(item.id)));
            let value = Kind::Literal(DataType::Enum(item.id));
            kinds.push((labelled(&item.name, " literal"), value));
        }
        for signal in &symbols.signals {
            kinds.push((labelled("Emit ", &signal.name), Kind::Emit(signal.id)));
            kinds.push((labelled("On ", &signal.name), Kind::Handler(signal.id)));
            kinds.push((labelled("Await ", &signal.name), Kind::Await(signal.id)));
        }
        for import in &symbols.imports {
            for member in &import.members {
                let mut path = labelled(&import.name, ".");
                path.push_str(&member.name);
                let id = member.id;
                let (first, second) = match member.shape {
                    Shape::Variable { .. } => {
                        (("Get ", Kind::Get(id)), Some(("Set ", Kind::Set(id))))
                    }
                    Shape::Function { .. } => (("Call ", Kind::Call(id)), None),
                    Shape::Signal { .. } => {
                        (("Emit ", Kind::Emit(id)), Some(("On ", Kind::Handler(id))))
                    }
                };
                for (verb, kind) in std::iter::once(first).chain(second) {
                    kinds.push((labelled(verb, &path), kind));
                }
            }
        }
        for item in &symbols.macros {
            if let Some(name) = authoring.name(item.graph) {
                kinds.push((labelled("Use ", name), Kind::Expand(item.id)));
            }
            kinds.push((String::from("Inputs"), Kind::Inputs(item.id)));
            kinds.push((String::from("Outputs"), Kind::Outputs(item.id)));
        }
        for ty in collection_types(symbols) {
            let name = symbols.type_name(ty);
            kinds.push((labelled(&name, " literal"), Kind::Literal(ty)));
            for operation in Operation::ALL.into_iter().filter(|op| op.admits(ty)) {
                let mut label = labelled(operation.label(), " · ");
                label.push_str(&name);
                kinds.push((label, Kind::Collection(operation, ty)));
            }
        }
        kinds
    }
}

/// The collection types the document already uses, after one of each shape
/// that is always offered.
fn collection_types(symbols: &Symbols) -> Vec<DataType> {
    let mut types = Vec::from([
        DataType::List(Item::Integer),
        DataType::Set(Key::Text),
        DataType::Map(Key::Text, Item::Integer),
    ]);
    for value in symbols.each_default() {
        // A collection of collections brings the ones inside it, which are
        // what its operations hand over.
        let mut held = Some(value.data_type());
        while let Some(ty) = held {
            held = match ty {
                DataType::List(of) | DataType::Map(_, of) => Some(of.ty()),
                DataType::Set(_) => None,
                _ => break,
            };
            if !types.contains(&ty) {
                types.push(ty);
            }
        }
    }
    types
}

#[cfg(test)]
mod tests {
    use super::{DataType, Item, Key, Scope, SymbolId, Symbols, Variable, collection_types};
    use visual::graph::Literal;
    use visual::semantic::{Access, Visibility};

    #[test]
    fn the_collections_inside_a_used_collection_are_offered_too()
    -> Result<(), Box<dyn std::error::Error>> {
        let words = DataType::List(Item::Text);
        let index = DataType::Map(Key::Text, Item::of(words).ok_or("too deep")?);
        let mut symbols = Symbols::default();
        symbols.variables.push(Variable {
            id: SymbolId::new(0),
            name: "index".into(),
            default: Literal::default_of(index),
            access: Access::default(),
            scope: Scope::Member,
            visibility: Visibility::Public,
        });
        let types = collection_types(&symbols);
        assert!(types.contains(&index));
        assert!(types.contains(&words));
        Ok(())
    }
}
