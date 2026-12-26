//! The questions the project graph answers: what is called something, what
//! depends on a thing, and how one thing depends on another.

use super::super::access::Workspace;
use super::super::compile::Compiled;
use super::super::contract::{Code, DocumentStamp, Refusal, Verb, object, text};
use super::super::params::Params;
use super::super::project::{Listed, loaded};
use super::super::query::count;
use super::walk::{Order, Toward, walk};
use super::{DEPTH, HOPS, ProjectGraph, Target};
use crate::studio::matching;
use builder::Json;
use visual::authoring::Authoring;
use visual::document::GraphId;
use visual::graph::SymbolId;

/// A thing as a request names it.
struct Asked {
    path: String,
    symbol: Option<SymbolId>,
    graph: Option<GraphId>,
    node: Option<usize>,
}

impl Asked {
    fn read(params: &mut Params, name: &str) -> Result<Self, Refusal> {
        let mut held = Params::within(name, params.given(name)?)?;
        let asked = Self {
            path: held.text("path")?,
            symbol: held.optional("symbol")?.map(SymbolId::new),
            graph: held.optional("graph")?.map(GraphId::new),
            node: held.optional("node")?,
        };
        held.end()?;
        let both = asked.symbol.is_some() && asked.graph.is_some();
        if both || (asked.node.is_some() && asked.graph.is_none()) {
            let why = "A thing is a path, with a symbol, or with a graph and maybe its node";
            return Err(Refusal::new(Code::Malformed, why));
        }
        Ok(asked)
    }

    fn found(
        &self,
        documents: &[(DocumentStamp, Authoring)],
        graph: &ProjectGraph<'_>,
    ) -> Result<usize, Refusal> {
        let missing = |what: &str| {
            let message = [&self.path, " has no such ", what].concat();
            Refusal::new(Code::NotFound, message)
        };
        let held = documents
            .iter()
            .find(|(stamp, _)| stamp.path.eq_ignore_ascii_case(&self.path));
        let (_, held) = held.ok_or_else(|| {
            let message = [&self.path, " is not a document that can be read"].concat();
            Refusal::new(Code::NotFound, message)
        })?;
        let id = held.id();
        let target = match (self.symbol, self.graph) {
            (Some(symbol), _) => {
                if !held.symbols().declares(symbol) {
                    return Err(missing("declaration"));
                }
                Target::Declaration(held.referent(symbol))
            }
            (None, Some(of)) => match self.node {
                None => Target::Graph(id, of),
                Some(number) => {
                    let session = held.session(of).ok_or_else(|| missing("graph"))?;
                    let mut nodes = session.graph().nodes();
                    let node = nodes.find(|node| node.id().number() == number);
                    Target::Node(id, of, node.ok_or_else(|| missing("node"))?.id())
                }
            },
            (None, None) => Target::Document(id),
        };
        graph.find(&target).ok_or_else(|| missing("thing"))
    }
}

/// What a walk about `at` starts from: a document with all it holds, and a
/// declaration with its members.
fn seeds(graph: &ProjectGraph<'_>, at: usize) -> Vec<usize> {
    let Some(thing) = graph.things.get(at) else {
        return Vec::new();
    };
    let all = graph.things.iter().enumerate();
    let all = all.filter(|(other, held)| {
        let within = matches!(thing.target, Target::Document(_)) && held.home == thing.home;
        *other != at && (within || held.owner == Some(at))
    });
    let mut seeds = Vec::from([at]);
    seeds.extend(all.map(|(other, _)| other));
    seeds
}

fn unread_json(unread: &[Listed]) -> Json {
    Json::List(unread.iter().map(Listed::json).collect())
}

/// `search_project`: names, titles, pins and comments that hold a text.
pub(in crate::api) fn search(
    workspace: &Workspace,
    mut params: Params,
) -> Result<Compiled, Refusal> {
    let sought = params.text("text")?.to_lowercase();
    let kind = params.optional_text("kind")?;
    let window = params.window(workspace.limits().items)?;
    params.end()?;
    let kinds = ["document", "declaration", "graph", "node", "comment"];
    if kind.as_deref().is_some_and(|kind| !kinds.contains(&kind)) {
        return Err(super::super::params::wrong(
            "kind",
            "document, declaration, graph, node or comment",
        ));
    }
    if sought.is_empty() {
        return Err(super::super::params::wrong("text", "not empty"));
    }
    let wanted = |held: &str| kind.as_deref().is_none_or(|kind| kind == held);
    let (documents, unread) = loaded(workspace)?;
    let graph = ProjectGraph::of(&documents);
    // The thing found, what kind of hit it is and, of a node or comment, the
    // words the editor's own search finds it by.
    let mut hits: Vec<(usize, &str, Option<String>)> = Vec::new();
    for (at, thing) in graph.things.iter().enumerate() {
        let sort = match thing.target {
            Target::Document(_) => "document",
            Target::Declaration(_) => "declaration",
            Target::Graph(..) => "graph",
            Target::Node(..) => continue,
        };
        if wanted(sort) && thing.name.to_lowercase().contains(&sought) {
            hits.push((at, sort, None));
        }
    }
    for (_, held) in &documents {
        for (of, _) in held.graphs() {
            let Some(session) = held.session(of) else {
                continue;
            };
            for (node, label) in matching(session.graph(), &sought) {
                let (target, sort) = match node {
                    Some(node) => (Target::Node(held.id(), of, node), "node"),
                    None => (Target::Graph(held.id(), of), "comment"),
                };
                if wanted(sort)
                    && let Some(at) = graph.find(&target)
                {
                    hits.push((at, sort, Some(label)));
                }
            }
        }
    }
    let total = hits.len();
    let items = hits.iter().skip(window.offset).take(window.limit);
    let items: Vec<Json> = items
        .map(|(at, sort, label)| {
            let mut members = graph.stated(*at);
            members.push((String::from("kind"), text(sort)));
            if let Some(label) = label {
                members.push((String::from("label"), text(label)));
            }
            Json::Object(members)
        })
        .collect();
    let end = window.offset.saturating_add(items.len());
    let next = if end < total { count(end) } else { Json::Null };
    let result = Vec::from([
        ("total", count(total)),
        ("offset", count(window.offset)),
        ("next", next),
        ("items", Json::List(items)),
        ("unread", unread_json(&unread)),
    ]);
    Ok(Compiled::of(Verb::SearchProject, false, result))
}

/// `trace_impact`: what depends on a thing, each with the links that say why.
pub(in crate::api) fn trace(
    workspace: &Workspace,
    mut params: Params,
) -> Result<Compiled, Refusal> {
    let asked = Asked::read(&mut params, "target")?;
    let depth = params.up_to("depth", DEPTH.0, DEPTH.1)?;
    let most = workspace.limits().items;
    let limit = params.up_to("limit", most, most)?;
    params.end()?;
    let (documents, unread) = loaded(workspace)?;
    let graph = ProjectGraph::of(&documents);
    let at = asked.found(&documents, &graph)?;
    let seeds = seeds(&graph, at);
    let order = Order {
        toward: Toward::Dependents,
        seeds: &seeds,
        // What runs or takes data after a node depends on it; of anything
        // else the connections would only list every node downstream.
        flows: matches!(graph.things.get(at), Some(thing) if thing.sort == "node"),
        depth,
        count: limit,
        goal: None,
    };
    let walked = walk(&graph, &order);
    let hits = walked.reached.iter().enumerate();
    let hits = hits.filter(|(_, held)| held.depth > 0).map(|(step, held)| {
        let mut members = graph.stated(held.thing);
        let chain = walked.chain(step).into_iter();
        let chain = chain.map(|link| graph.link_json(link)).collect();
        members.push((String::from("depth"), count(held.depth)));
        members.push((String::from("chain"), Json::List(chain)));
        Json::Object(members)
    });
    let hits: Vec<Json> = hits.collect();
    let truncated = if walked.more {
        text("count")
    } else if walked.deeper {
        text("depth")
    } else {
        Json::Null
    };
    let result = Vec::from([
        ("target", Json::Object(graph.stated(at))),
        ("total", count(hits.len())),
        ("hits", Json::List(hits)),
        ("truncated", truncated),
        ("unread", unread_json(&unread)),
    ]);
    Ok(Compiled::of(Verb::TraceImpact, false, result))
}

/// `find_path`: the shortest chain by which `from` depends on `to`.
pub(in crate::api) fn path(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let from = Asked::read(&mut params, "from")?;
    let to = Asked::read(&mut params, "to")?;
    let hops = params.up_to("hops", HOPS.0, HOPS.1)?;
    params.end()?;
    let (documents, unread) = loaded(workspace)?;
    let graph = ProjectGraph::of(&documents);
    let from = from.found(&documents, &graph)?;
    let to = to.found(&documents, &graph)?;
    let seeds = seeds(&graph, from);
    let order = Order {
        toward: Toward::Dependencies,
        seeds: &seeds,
        flows: true,
        depth: hops,
        count: graph.things.len(),
        goal: Some(to),
    };
    let walked = walk(&graph, &order);
    let step = walked.reached.iter().position(|held| held.thing == to);
    let chain = step.map(|step| walked.chain(step));
    let links = chain.into_iter().flatten().rev();
    let links = links.map(|link| graph.link_json(link)).collect();
    let result = Vec::from([
        (
            "ends",
            object([
                ("from", Json::Object(graph.stated(from))),
                ("to", Json::Object(graph.stated(to))),
            ]),
        ),
        ("found", Json::Bool(step.is_some())),
        // Not found within the hops is not the same as not there.
        ("exhausted", Json::Bool(step.is_none() && walked.deeper)),
        ("path", Json::List(links)),
        ("unread", unread_json(&unread)),
    ]);
    Ok(Compiled::of(Verb::FindPath, false, result))
}
