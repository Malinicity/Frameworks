//! What a document declares, everything a node can refer to among it.

use super::super::contract::{Refusal, object, text};
use super::super::params::Window;
use super::words::{data_types, graph, optional, port, symbol};
use super::{Found, missing, page};
use builder::Json;
use visual::authoring::Authoring;
use visual::document::{GraphId, declaration_records};
use visual::graph::{DataType, SymbolId};
use visual::semantic::{Held, Scope, Shape, Symbols};

pub(in crate::api) struct Entry<'a> {
    pub(in crate::api) id: SymbolId,
    pub(in crate::api) sort: &'static str,
    pub(in crate::api) name: &'a str,
    /// The declaration it is part of.
    pub(in crate::api) owner: Option<SymbolId>,
    /// The graph that is its body.
    pub(in crate::api) graph: Option<GraphId>,
    ty: Option<DataType>,
}

impl<'a> Entry<'a> {
    const fn new(id: SymbolId, sort: &'static str, name: &'a str) -> Self {
        Self {
            id,
            sort,
            name,
            owner: None,
            graph: None,
            ty: None,
        }
    }

    const fn of(mut self, owner: Option<SymbolId>) -> Self {
        self.owner = owner;
        self
    }

    const fn typed(mut self, ty: Option<DataType>) -> Self {
        self.ty = ty;
        self
    }

    fn members(&self, symbols: &Symbols) -> Vec<(String, Json)> {
        let mut members = Vec::from([
            (String::from("symbol"), symbol(self.id)),
            (String::from("sort"), text(self.sort)),
            (String::from("name"), text(self.name)),
            (String::from("owner"), self.owner.map_or(Json::Null, symbol)),
            (String::from("graph"), self.graph.map_or(Json::Null, graph)),
        ]);
        if let Some(ty) = self.ty {
            let ty = data_types(ty, symbols).into_iter();
            members.extend(ty.map(|(name, value)| (String::from(name), value)));
        }
        members
    }
}

/// Every declaration and every member of one, by sort and then as the document
/// orders them.
pub(in crate::api) fn entries(held: &Authoring) -> Vec<Entry<'_>> {
    let symbols = held.symbols();
    let mut all = Vec::new();
    all.extend(symbols.variables.iter().map(|item| {
        let owner = match item.scope {
            Scope::Member => None,
            Scope::Local(owner) | Scope::Class(owner) => Some(owner),
        };
        let entry = Entry::new(item.id, "variable", &item.name);
        entry.of(owner).typed(Some(item.ty()))
    }));
    let body = |id: GraphId| held.name(id).map_or("", |name| name);
    all.extend(symbols.functions.iter().map(|item| Entry {
        graph: Some(item.graph),
        ..Entry::new(item.id, "function", body(item.graph)).of(item.owner)
    }));
    for item in &symbols.structures {
        all.push(Entry::new(item.id, "structure", &item.name));
        all.extend(item.fields.iter().map(|field| {
            let entry = Entry::new(field.id, "field", &field.name);
            entry.of(Some(item.id)).typed(Some(field.ty()))
        }));
    }
    for item in &symbols.enumerations {
        all.push(Entry::new(item.id, "enumeration", &item.name));
        let cases = item.cases.iter();
        all.extend(cases.map(|case| Entry::new(case.id, "case", &case.name).of(Some(item.id))));
    }
    let signals = symbols.signals.iter();
    all.extend(signals.map(|item| Entry::new(item.id, "signal", &item.name).of(item.owner)));
    let classes = symbols.classes.iter();
    all.extend(classes.map(|item| Entry::new(item.id, "class", &item.name)));
    for item in &symbols.imports {
        all.push(Entry::new(item.id, "import", &item.name));
        all.extend(item.members.iter().map(|member| {
            let entry = Entry::new(member.id, "import_member", &member.name);
            entry.of(Some(item.id))
        }));
    }
    all.extend(symbols.macros.iter().map(|item| {
        let sort = match item.parent {
            Some(_) => "collapsed_graph",
            None => "macro",
        };
        Entry {
            graph: Some(item.graph),
            ..Entry::new(item.id, sort, body(item.graph))
        }
    }));
    all.extend(symbols.contents.iter().map(|item| {
        let sort = match &item.what {
            Held::Table(_) => "table",
            Held::Timeline(_) => "timeline",
            Held::Dialogue(_) => "dialogue",
            Held::StateTree(_) => "state_tree",
            Held::Query(_) => "query",
            Held::Widget(_) => "widget",
            Held::Animation(_) => "animation",
        };
        Entry::new(item.id, sort, &item.name)
    }));
    for item in &symbols.natives {
        all.push(Entry::new(item.id, "engine_class", &item.name));
        all.extend(item.members.iter().map(|member| {
            let entry = Entry::new(member.id, "engine_member", &member.name);
            entry.of(Some(item.id))
        }));
    }
    all
}

pub(super) fn list(held: &Authoring, window: Window) -> Found {
    page(window, &entries(held), |entry| {
        Json::Object(entry.members(held.symbols()))
    })
}

/// The declarations that are only `id`, which is none for a member of one.
fn alone(symbols: &Symbols, id: SymbolId) -> Symbols {
    let mut alone = Symbols::default();
    alone.variables.extend(symbols.variable(id).cloned());
    alone.functions.extend(symbols.function(id).cloned());
    alone.structures.extend(symbols.structure(id).cloned());
    alone.enumerations.extend(symbols.enumeration(id).cloned());
    alone.signals.extend(symbols.signal(id).cloned());
    alone.classes.extend(symbols.class(id).cloned());
    alone.imports.extend(symbols.import(id).cloned());
    alone.macros.extend(symbols.expansion(id).cloned());
    alone.contents.extend(symbols.content(id).cloned());
    alone.natives.extend(symbols.native(id).cloned());
    alone
}

/// The inputs and outputs of what has them.
fn signature(symbols: &Symbols, id: SymbolId) -> Option<[Vec<Json>; 2]> {
    let ports =
        |held: &[visual::semantic::Port]| held.iter().map(|held| port(held, symbols)).collect();
    if let Some(function) = symbols.function(id) {
        return Some([ports(&function.inputs), ports(&function.outputs)]);
    }
    if let Some(signal) = symbols.signal(id) {
        return Some([ports(&signal.parameters), Vec::new()]);
    }
    let imported = symbols.imports.iter().flat_map(|item| &item.members);
    let mut imported = imported.map(|member| (member.id, &member.shape));
    let native = symbols.natives.iter().flat_map(|item| &item.members);
    let mut native = native.map(|member| (member.id, &member.shape));
    let found = imported.find(|(held, _)| *held == id);
    let (_, shape) = found.or_else(|| native.find(|(held, _)| *held == id))?;
    let taken = |held: &[visual::semantic::TakenPort]| {
        held.iter().map(|held| port(&held.port, symbols)).collect()
    };
    match shape {
        Shape::Function {
            inputs, outputs, ..
        } => Some([taken(inputs), taken(outputs)]),
        Shape::Signal { parameters } => Some([taken(parameters), Vec::new()]),
        Shape::Variable { .. } | Shape::Constant(_) => None,
    }
}

pub(super) fn define(held: &Authoring, id: SymbolId) -> Result<Found, Refusal> {
    let symbols = held.symbols();
    let all = entries(held);
    let entry = all.iter().find(|entry| entry.id == id);
    let entry = entry.ok_or_else(|| missing("declaration"))?;
    let mut members = entry.members(symbols);
    let parts = all.iter().filter(|part| part.owner == Some(id));
    let parts = parts.map(|part| {
        object([
            ("symbol", symbol(part.id)),
            ("sort", text(part.sort)),
            ("name", text(part.name)),
        ])
    });
    members.push((String::from("members"), Json::List(parts.collect())));
    if let Some([inputs, outputs]) = signature(symbols, id) {
        members.push((String::from("inputs"), Json::List(inputs)));
        members.push((String::from("outputs"), Json::List(outputs)));
    }
    let deprecated = optional(symbols.deprecation(id));
    members.push((String::from("deprecated"), deprecated));
    // The whole definition, in the words the document writes it with.
    let records = declaration_records(&alone(symbols, id));
    let records = records.lines().map(text).collect();
    members.push((String::from("records"), Json::List(records)));
    Ok(Found::One(Json::Object(members)))
}
