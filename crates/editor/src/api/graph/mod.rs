//! One graph of the project, derived from its documents for each request and
//! kept by none. A thing is told apart by the identities the documents hold,
//! never by a name or by emitted code.

mod ask;
mod walk;

pub(super) use ask::{path, search, trace};

/// Links followed by `trace_impact` unless it says otherwise, and the most.
pub(crate) const DEPTH: (usize, usize) = (8, 32);
/// Links of a chain `find_path` looks for unless it says otherwise, and the most.
pub(crate) const HOPS: (usize, usize) = (16, 64);

use super::contract::{DocumentStamp, identity, text};
use super::query::{count, entries, graph_json, role_name, symbol_json};
use builder::Json;
use std::collections::{BTreeMap, BTreeSet};
use visual::authoring::{Authoring, Referent, Role};
use visual::document::{DocumentId, GraphId};
use visual::graph::{NodeId, SymbolId};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Target {
    Document(DocumentId),
    /// By what declares it, wherever it is taken to.
    Declaration(Referent),
    Graph(DocumentId, GraphId),
    Node(DocumentId, GraphId, NodeId),
}

pub(super) struct Thing {
    pub(super) target: Target,
    /// The place of its document among those read. The engine's have none.
    pub(super) home: Option<usize>,
    pub(super) sort: &'static str,
    pub(super) name: String,
    /// What the document of `home` calls a declaration.
    symbol: Option<SymbolId>,
    /// The declaration a member is part of.
    pub(super) owner: Option<usize>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Kind {
    Contains,
    Calls,
    Reads,
    Writes,
    Uses,
    Imports,
    Exec,
    Data,
}

impl Kind {
    const fn name(self) -> &'static str {
        match self {
            Self::Contains => "contains",
            Self::Calls => "calls",
            Self::Reads => "reads",
            Self::Writes => "writes",
            Self::Uses => "uses",
            Self::Imports => "imports",
            Self::Exec => "exec",
            Self::Data => "data",
        }
    }

    /// What runs or flows leads on: the far end depends on the near one. Of
    /// every other link the near end depends on the far one.
    pub(super) const fn flows(self) -> bool {
        matches!(self, Self::Exec | Self::Data)
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Link {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) kind: Kind,
    /// What a node does with a declaration, more exactly than the kind.
    role: Option<&'static str>,
}

pub(super) struct ProjectGraph<'a> {
    documents: &'a [(DocumentStamp, Authoring)],
    pub(super) things: Vec<Thing>,
    index: BTreeMap<Target, usize>,
    pub(super) links: Vec<Link>,
}

const fn kind_of(role: Role) -> Kind {
    match role {
        Role::Call => Kind::Calls,
        Role::Read => Kind::Reads,
        Role::Write => Kind::Writes,
        _ => Kind::Uses,
    }
}

impl<'a> ProjectGraph<'a> {
    pub(super) fn of(documents: &'a [(DocumentStamp, Authoring)]) -> Self {
        let mut built = Self {
            documents,
            things: Vec::new(),
            index: BTreeMap::new(),
            links: Vec::new(),
        };
        let mut links = BTreeSet::new();
        for (at, (stamp, held)) in documents.iter().enumerate() {
            built.graphs(at, stamp, held, &mut links);
        }
        // What every document declares is known before what refers to it.
        for (at, (_, held)) in documents.iter().enumerate() {
            built.declarations(at, held, &mut links);
        }
        for (_, held) in documents {
            built.uses(held, &mut links);
        }
        built.links = links.into_iter().collect();
        built
    }

    pub(super) fn find(&self, target: &Target) -> Option<usize> {
        self.index.get(target).copied()
    }

    fn add(&mut self, thing: Thing) -> usize {
        if let Some(found) = self.find(&thing.target) {
            return found;
        }
        let at = self.things.len();
        self.index.insert(thing.target.clone(), at);
        self.things.push(thing);
        at
    }

    fn plain(target: Target, home: usize, sort: &'static str, name: &str) -> Thing {
        Thing {
            target,
            home: Some(home),
            sort,
            name: String::from(name),
            symbol: None,
            owner: None,
        }
    }

    /// The document, its graphs, their nodes and what connects them.
    fn graphs(
        &mut self,
        at: usize,
        stamp: &DocumentStamp,
        held: &Authoring,
        links: &mut BTreeSet<Link>,
    ) {
        let id = held.id();
        let document = self.add(Self::plain(
            Target::Document(id),
            at,
            "document",
            &stamp.path,
        ));
        for (graph, name) in held.graphs() {
            let thing = self.add(Self::plain(Target::Graph(id, graph), at, "graph", name));
            links.insert(link(document, thing, Kind::Contains));
            let Some(session) = held.session(graph) else {
                continue;
            };
            let content = session.graph();
            for node in content.nodes() {
                let target = Target::Node(id, graph, node.id());
                let node = self.add(Self::plain(target, at, "node", node.title()));
                links.insert(link(thing, node, Kind::Contains));
            }
            for edge in content.edges() {
                let source = content.node(edge.from.node);
                let carried = source.and_then(|node| node.output_type(edge.from.pin));
                let kind = if carried.is_some() {
                    Kind::Data
                } else {
                    Kind::Exec
                };
                let end = |node| self.find(&Target::Node(id, graph, node));
                if let (Some(from), Some(to)) = (end(edge.from.node), end(edge.to.node)) {
                    links.insert(link(from, to, kind));
                }
            }
        }
    }

    fn declarations(&mut self, at: usize, held: &Authoring, links: &mut BTreeSet<Link>) {
        let id = held.id();
        let Some(document) = self.find(&Target::Document(id)) else {
            return;
        };
        let all = entries(held);
        let mut owned = Vec::new();
        for entry in &all {
            let referent = held.referent(entry.id);
            let own = matches!(&referent, Referent::Declared(origin) if origin.document == id);
            let engine = matches!(referent, Referent::Engine { .. });
            if !own && !engine {
                continue;
            }
            let thing = self.add(Thing {
                target: Target::Declaration(referent),
                home: own.then_some(at),
                sort: entry.sort,
                name: String::from(entry.name),
                symbol: own.then_some(entry.id),
                owner: None,
            });
            if !own {
                continue;
            }
            links.insert(link(document, thing, Kind::Contains));
            owned.push((thing, entry.owner));
            if let Some(body) = entry.graph
                && let Some(body) = self.find(&Target::Graph(id, body))
            {
                links.insert(link(thing, body, Kind::Contains));
            }
        }
        for (thing, owner) in owned {
            let owner =
                owner.and_then(|owner| self.find(&Target::Declaration(held.referent(owner))));
            if let Some(thing) = self.things.get_mut(thing) {
                thing.owner = owner;
            }
        }
        for import in &held.symbols().imports {
            if let Some(source) = self.find(&Target::Document(import.document)) {
                links.insert(link(document, source, Kind::Imports));
            }
        }
        for (_, origin) in held.symbols().borrowed() {
            let source = self.find(&Target::Document(origin.document));
            if let Some(source) = source.filter(|source| *source != document) {
                links.insert(link(document, source, Kind::Imports));
            }
        }
    }

    /// What the nodes and declarations of `held` refer to.
    fn uses(&self, held: &Authoring, links: &mut BTreeSet<Link>) {
        let id = held.id();
        let Some(document) = self.find(&Target::Document(id)) else {
            return;
        };
        for entry in entries(held) {
            let referent = held.referent(entry.id);
            let away = matches!(&referent, Referent::Declared(origin) if origin.document != id);
            let Some(used) = self.find(&Target::Declaration(referent)) else {
                continue;
            };
            if away {
                links.insert(link(document, used, Kind::Imports));
            }
            for found in held.references(entry.id) {
                if found.role == Role::Declaration {
                    continue;
                }
                let user = match (found.graph, found.node) {
                    (Some(graph), Some(node)) => self.find(&Target::Node(id, graph, node)),
                    (Some(graph), None) => self.find(&Target::Graph(id, graph)),
                    (None, _) => Some(document),
                };
                if let Some(user) = user {
                    links.insert(Link {
                        role: Some(role_name(found.role)),
                        ..link(user, used, kind_of(found.role))
                    });
                }
            }
        }
    }

    /// What names the thing at `at`, so that a next request can ask about it.
    fn named(&self, at: usize) -> Vec<(String, Json)> {
        let Some(thing) = self.things.get(at) else {
            return Vec::new();
        };
        let mut members = Vec::from([
            (String::from("sort"), text(thing.sort)),
            (String::from("name"), text(&thing.name)),
        ]);
        let home = thing.home.and_then(|home| self.documents.get(home));
        if let Some((stamp, _)) = home {
            members.push((String::from("path"), text(&stamp.path)));
        }
        if let Some(symbol) = thing.symbol {
            members.push((String::from("symbol"), symbol_json(symbol)));
        }
        match &thing.target {
            Target::Graph(_, graph) => {
                members.push((String::from("graph"), graph_json(*graph)));
            }
            Target::Node(_, graph, node) => {
                members.push((String::from("graph"), graph_json(*graph)));
                members.push((String::from("node"), count(node.number())));
            }
            Target::Declaration(Referent::Engine { class, member }) => {
                members.push((String::from("class"), text(class)));
                if let Some(member) = member {
                    members.push((String::from("member"), text(member)));
                }
            }
            Target::Document(_) | Target::Declaration(Referent::Declared(_)) => {}
        }
        members
    }

    /// The same, with the identity and revision an edit of it starts from.
    pub(super) fn stated(&self, at: usize) -> Vec<(String, Json)> {
        let mut members = self.named(at);
        let thing = self.things.get(at);
        let home = thing.and_then(|thing| self.documents.get(thing.home?));
        if let Some((stamp, _)) = home {
            members.push((String::from("document"), identity(stamp.id)));
            members.push((String::from("revision"), stamp.revision.json()));
        }
        members
    }

    pub(super) fn link_json(&self, at: usize) -> Json {
        let Some(held) = self.links.get(at) else {
            return Json::Null;
        };
        let mut members = Vec::from([(String::from("kind"), text(held.kind.name()))]);
        if let Some(role) = held.role {
            members.push((String::from("role"), text(role)));
        }
        members.push((String::from("from"), Json::Object(self.named(held.from))));
        members.push((String::from("to"), Json::Object(self.named(held.to))));
        Json::Object(members)
    }
}

fn link(from: usize, to: usize, kind: Kind) -> Link {
    Link {
        from,
        to,
        kind,
        role: None,
    }
}
