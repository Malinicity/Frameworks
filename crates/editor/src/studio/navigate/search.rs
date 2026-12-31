//! What is found in the documents of the project: text, the uses of one
//! thing, and what each document depends on.

use super::Place;
use crate::studio::Studio;
use crate::studio::build::Target;
use std::collections::BTreeMap;
use visual::authoring::{Authoring, Reference, Referent, Role};
use visual::graph::{Graph, Literal, NodeId, Parts, SymbolId};
use visual::semantic::Scope;

/// Results kept of one search.
pub(super) const HITS: usize = 500;

#[derive(Clone, Debug)]
pub struct Hit {
    pub label: String,
    /// Where it leads. What only names the rows after it leads nowhere.
    pub place: Option<Place>,
}

/// Something whose uses are looked for.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Subject {
    /// A declaration of a document, or something of the engine.
    Symbol(Referent),
    /// A file of the project.
    File(String),
}

fn mentions(text: &str, lowered: &str) -> bool {
    text.to_lowercase().contains(lowered)
}

/// What of `graph` holds `lowered`: its nodes, and its comments with no node.
pub(crate) fn matching(
    graph: &Graph,
    lowered: &str,
) -> impl Iterator<Item = (Option<NodeId>, String)> {
    let nodes = graph.nodes().filter_map(move |node| {
        let title = node.title();
        if mentions(title, lowered) || mentions(node.kind().category(), lowered) {
            return Some((Some(node.id()), String::from(title)));
        }
        let mut pins = node.inputs().iter().chain(node.outputs());
        let pin = pins.find(|spec| mentions(spec.label(), lowered))?;
        Some((Some(node.id()), [title, " · ", pin.label()].concat()))
    });
    let frames = graph
        .frames()
        .filter(move |frame| mentions(frame.title(), lowered));
    nodes.chain(frames.map(|frame| (None, [frame.title(), " · comment"].concat())))
}

/// What the document itself declares, with what it is called.
fn declared(authoring: &Authoring) -> Vec<(SymbolId, &'static str, &str)> {
    let symbols = authoring.symbols();
    let mut all: Vec<(SymbolId, &str, &str)> = Vec::new();
    let classes = symbols.classes.iter();
    all.extend(classes.map(|held| (held.id, "class", &*held.name)));
    let functions = symbols.functions.iter();
    all.extend(functions.filter_map(|held| {
        let name = authoring.name(held.graph)?;
        Some((held.id, "function", name))
    }));
    let macros = symbols.macros.iter().filter(|held| held.source.is_here());
    all.extend(macros.filter_map(|held| {
        let name = authoring.name(held.graph)?;
        Some((held.id, "macro", name))
    }));
    let variables = symbols.variables.iter();
    let variables = variables.filter(|held| !matches!(held.scope, Scope::Local(_)));
    all.extend(variables.map(|held| (held.id, "variable", &*held.name)));
    let signals = symbols.signals.iter();
    all.extend(signals.map(|held| (held.id, "signal", &*held.name)));
    let structures = symbols.structures.iter();
    let structures = structures.filter(|held| held.source.is_here());
    all.extend(structures.map(|held| (held.id, "structure", &*held.name)));
    let enumerations = symbols.enumerations.iter();
    let enumerations = enumerations.filter(|held| held.source.is_here());
    all.extend(enumerations.map(|held| (held.id, "enumeration", &*held.name)));
    let contents = symbols.contents.iter();
    all.extend(contents.map(|held| (held.id, "data", &*held.name)));
    all
}

/// The files `value` names.
fn files(value: &Literal, found: &mut Vec<String>) {
    const ROOT: &str = "res://";
    match value {
        Literal::Stored { path, .. } if !path.is_empty() => found.push(path.to_string()),
        Literal::Text(text) | Literal::Builtin(_, Parts::Text(text)) if text.starts_with(ROOT) => {
            found.push(text.to_string());
        }
        Literal::Record { fields, .. } => fields.iter().for_each(|(_, held)| files(held, found)),
        Literal::List { items, .. } | Literal::Set { items, .. } => {
            items.iter().for_each(|held| files(held, found));
        }
        Literal::Map { entries, .. } => entries.iter().for_each(|(key, held)| {
            files(key, found);
            files(held, found);
        }),
        _ => {}
    }
}

impl Subject {
    /// What the symbol `id` of a document is for the whole project.
    pub(super) fn of(authoring: &Authoring, id: SymbolId) -> Self {
        Self::Symbol(authoring.referent(id))
    }

    /// What it is called where it is held as `id`.
    pub(super) fn name(authoring: &Authoring, id: SymbolId) -> String {
        let symbols = authoring.symbols();
        match authoring.referent(id) {
            Referent::Engine {
                class,
                member: None,
            } => class,
            Referent::Engine {
                class,
                member: Some(member),
            } => [&class, ".", &member].concat(),
            Referent::Declared(_) => {
                let mut own = declared(authoring).into_iter();
                let own = own.find(|(held, ..)| *held == id).map(|(.., name)| name);
                let taken = || symbols.class_name(id);
                let member = || Some(&*symbols.taken(id)?.1.name);
                let name = own.or_else(taken).or_else(member);
                name.map_or_else(|| String::from("this declaration"), String::from)
            }
        }
    }

    /// Where `authoring` uses it, apart from where it is declared.
    fn uses(&self, authoring: &Authoring) -> Vec<(&'static str, Option<Reference>)> {
        let ids = match self {
            Self::Symbol(referent) => authoring.identities(referent),
            Self::File(path) => return self::named(authoring, path),
        };
        let all = ids.into_iter().flat_map(|id| authoring.references(id));
        let all = all.filter(|held| held.role != Role::Declaration);
        all.map(|held| (held.role.label(), Some(held))).collect()
    }
}

/// Where `authoring` names the file at `path`.
pub(crate) fn named(authoring: &Authoring, path: &str) -> Vec<(&'static str, Option<Reference>)> {
    let holds = |value: &Literal| {
        let mut found = Vec::new();
        files(value, &mut found);
        found.iter().any(|held| held == path)
    };
    let mut all = Vec::new();
    let declared = authoring.symbols().each_default();
    all.extend(
        declared
            .filter(|value| holds(value))
            .map(|_| ("Default", None)),
    );
    for (graph, _) in authoring.graphs() {
        let Some(session) = authoring.session(graph) else {
            continue;
        };
        let nodes = session.graph().nodes();
        let nodes = nodes.filter(|node| node.literal().is_some_and(&holds));
        all.extend(nodes.map(|node| {
            let held = Reference {
                role: Role::Value,
                graph: Some(graph),
                node: Some(node.id()),
            };
            (Role::Value.label(), Some(held))
        }));
    }
    all
}

/// Every thing `authoring` depends on that has a name of its own.
fn depends(authoring: &Authoring, found: &mut BTreeMap<Subject, String>) {
    let symbols = authoring.symbols();
    let own = symbols.classes.iter().map(|held| held.id);
    let taken = symbols.imports.iter().filter(|held| held.symbol.is_some());
    let natives = symbols.natives.iter().map(|held| held.id);
    for id in own.chain(taken.map(|held| held.id)).chain(natives) {
        let subject = Subject::of(authoring, id);
        let sort = match subject {
            Subject::Symbol(Referent::Engine { .. }) => "Godot · ",
            _ => "Class · ",
        };
        let name = [sort, &Subject::name(authoring, id)].concat();
        found.entry(subject).or_insert(name);
    }
    let mut paths = Vec::new();
    let defaults = symbols.each_default();
    defaults.for_each(|value| files(value, &mut paths));
    let graphs = authoring
        .graphs()
        .filter_map(|(id, _)| authoring.session(id));
    for session in graphs {
        let nodes = session.graph().nodes().filter_map(|node| node.literal());
        nodes.for_each(|value| files(value, &mut paths));
    }
    for path in paths {
        let name = ["File · ", &path].concat();
        found.entry(Subject::File(path)).or_insert(name);
    }
}

impl Studio {
    /// Why files are not to be taken away while an open document names one of them, which it
    /// may do in work that is not saved.
    pub(in crate::studio) fn named_open<'a>(
        &self,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> Option<String> {
        let documents = self.workspace.documents();
        let held = |path: &&str| {
            let mut open = documents.iter();
            open.any(|document| !named(document.authoring(), path).is_empty())
        };
        let path = paths.into_iter().find(held)?;
        Some(
            [
                "An open document refers to ",
                path,
                " · take that out first",
            ]
            .concat(),
        )
    }

    fn leads(
        &self,
        (key, authoring): (Option<u64>, &Authoring),
        held: &Reference,
    ) -> Option<Place> {
        let graph = held.graph?;
        Some(match key {
            Some(key) => Place::Open {
                tab: self.workspace.tab(key, graph.number()),
                node: held.node,
                revision: authoring.session(graph)?.revision(),
            },
            None => Place::Far(Target::graph(authoring.id().number(), graph, held.node)),
        })
    }

    pub(super) fn matches(&self, lowered: &str) -> Vec<Hit> {
        let mut hits = Vec::new();
        for (key, document, authoring) in self.sources() {
            let room = HITS.saturating_sub(hits.len());
            let own = declared(authoring).into_iter();
            let own = own.filter(|(.., name)| mentions(name, lowered));
            hits.extend(own.take(room).map(|(symbol, sort, name)| Hit {
                label: [document, "  ›  ", sort, " ", name].concat(),
                place: Some(Place::Far(Target::Declaration {
                    document: authoring.id().number(),
                    symbol,
                })),
            }));
            for (graph, name) in authoring.graphs() {
                let Some(session) = authoring.session(graph) else {
                    continue;
                };
                let room = HITS.saturating_sub(hits.len());
                let found = matching(session.graph(), lowered).take(room);
                hits.extend(found.map(|(node, label)| Hit {
                    label: [document, "  ›  ", name, "  ›  ", &label].concat(),
                    place: self.leads(
                        (key, authoring),
                        &Reference {
                            role: Role::Value,
                            graph: Some(graph),
                            node,
                        },
                    ),
                }));
            }
        }
        hits
    }

    /// Where the documents of the project use `subject`.
    pub(super) fn uses(&self, subject: &Subject) -> Vec<Hit> {
        let mut hits = Vec::new();
        for (key, document, authoring) in self.sources() {
            for (role, held) in subject.uses(authoring) {
                if hits.len() == HITS {
                    return hits;
                }
                let place = held.and_then(|held| self.leads((key, authoring), &held));
                let graph = held.and_then(|held| held.graph);
                let node = held.and_then(|held| {
                    let graph = authoring.session(held.graph?)?.graph();
                    Some(graph.node(held.node?)?.title())
                });
                let graph = graph.and_then(|graph| authoring.name(graph));
                let parts = [Some(document), graph, node, Some(role)];
                let parts: Vec<&str> = parts.into_iter().flatten().collect();
                hits.push(Hit {
                    label: parts.join("  ›  "),
                    place,
                });
            }
        }
        hits
    }

    /// What the documents of the project depend on, each followed by its
    /// uses.
    pub(super) fn dependencies(&self) -> Vec<Hit> {
        let mut found = BTreeMap::new();
        for (_, _, authoring) in self.sources() {
            depends(authoring, &mut found);
        }
        let mut hits = Vec::new();
        for (subject, name) in found {
            let uses = self.uses(&subject);
            let count = uses.len().to_string();
            let place = match &subject {
                Subject::Symbol(Referent::Declared(origin)) => {
                    Some(Place::Far(Target::Declaration {
                        document: origin.document.number(),
                        symbol: origin.symbol,
                    }))
                }
                _ => None,
            };
            hits.push(Hit {
                label: [&name, "  —  ", &count, " uses"].concat(),
                place,
            });
            hits.extend(uses.into_iter().map(|hit| Hit {
                label: ["        ", &hit.label].concat(),
                ..hit
            }));
            if hits.len() > HITS {
                hits.truncate(HITS);
                break;
            }
        }
        hits
    }
}
