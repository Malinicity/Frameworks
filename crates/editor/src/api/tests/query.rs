//! The query verbs, asked through the same entry an adapter uses.

use super::super::access::{Limits, Workspace};
use super::{Outcome, refused};
use crate::storage::tests::Scratch;
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use visual::authoring::{Authoring, Refactor};
use visual::document::{DocumentId, GraphId, encode};
use visual::graph::{DataType, Edit, Endpoint, GraphError, Kind, NodeId, Pin, Position, Session};
use visual::semantic::Scope;

type Made<T> = Result<T, Box<dyn Error>>;

/// A document with an empty graph `Main`.
fn blank(id: u128) -> Made<Authoring> {
    let session = Session::new(64, 64).map_err(GraphError::message)?;
    let made = Authoring::new(DocumentId::new(id), [(Box::from("Main"), session)]);
    Ok(made.map_err(|error| error.message())?)
}

fn commit(held: &mut Authoring, refactor: &Refactor) -> Made<visual::authoring::Outcome> {
    let plan = held.plan(refactor).map_err(|error| error.message())?;
    Ok(held.commit(plan).map_err(|error| error.message())?)
}

fn save(scratch: &Scratch, name: &str, held: &Authoring) -> Outcome {
    let data = held.snapshot().map_err(GraphError::message)?;
    let text = encode(&data).map_err(|_| "not encoded")?;
    fs::write(scratch.path().join(name), text)?;
    Ok(())
}

pub(super) struct Door {
    pub(super) scratch: Scratch,
    class: u32,
    count: u32,
    get: usize,
    fed: usize,
    pub(super) bare: usize,
}

fn place(held: &mut Authoring, kind: Kind, x: i32) -> Made<NodeId> {
    let placed = held.place(GraphId::new(0), kind, Position::new(x, 7));
    let placed = placed.map_err(GraphError::message)?;
    Ok(placed.ok_or("nothing was placed")?)
}

/// `door.fwdoc` declares a class and a variable, and reads and writes it.
/// `hall.fwdoc` imports the class. `torn.fwdoc` is no document.
pub(super) fn door() -> Made<Door> {
    let scratch = Scratch::new()?;
    fs::write(scratch.file("project.godot"), "config_version=5\n")?;
    let mut door = blank(0xD)?;
    let class = commit(&mut door, &Refactor::CreateClass)?.symbol;
    let class = class.ok_or("no class")?;
    let variable = Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    };
    let count = commit(&mut door, &variable)?.symbol.ok_or("no variable")?;
    let get = place(&mut door, Kind::Get(count), 0)?;
    let fed = place(&mut door, Kind::Set(count), 300)?;
    let bare = place(&mut door, Kind::Set(count), 600)?;
    let session = door.session(GraphId::new(0)).ok_or("no graph")?;
    let revision = session.revision();
    let end = |node| Endpoint {
        node,
        pin: Pin::Value,
    };
    let link = Edit::Connect(end(get), end(fed));
    let linked = door.edit(GraphId::new(0)).apply(revision, link);
    linked.map_err(GraphError::message)?;
    save(&scratch, "door.fwdoc", &door)?;

    let mut hall = blank(0xA)?;
    let import = Refactor::Import {
        document: DocumentId::new(0xD),
        symbol: class,
        name: "Door".into(),
    };
    let import = commit(&mut hall, &import)?.symbol.ok_or("no import")?;
    let typed = Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Object(import),
    };
    commit(&mut hall, &typed)?;
    save(&scratch, "hall.fwdoc", &hall)?;
    fs::write(scratch.file("torn.fwdoc"), "no document")?;
    Ok(Door {
        scratch,
        class: class.number(),
        count: count.number(),
        get: get.number(),
        fed: fed.number(),
        bare: bare.number(),
    })
}

fn request(verb: &str, params: &str) -> String {
    [
        r#"{"version":1,"id":"q","verb":""#,
        verb,
        r#"","params":"#,
        params,
        "}",
    ]
    .concat()
}

/// The result of the receipt the request is answered with.
fn ask(workspace: &Workspace, verb: &str, params: &str) -> Made<Json> {
    let response = super::super::answer(workspace, request(verb, params).as_bytes());
    let written = response.write(workspace.limits().response);
    if !written.done {
        return Err(written.text.into());
    }
    let written = parse_json(&written.text).ok_or("not JSON")?;
    let receipt = written.get("receipt").ok_or("no receipt")?;
    assert_eq!(receipt.get("verb").and_then(Json::text), Some(verb));
    Ok(receipt.get("result").ok_or("no result")?.clone())
}

fn at<'a>(held: &'a Json, path: &str) -> Made<&'a Json> {
    path.split('.').try_fold(held, |held, name| {
        let next = match name.parse::<usize>() {
            Ok(index) => held.list().get(index),
            Err(_) => held.get(name),
        };
        Ok(next.ok_or_else(|| ["nothing at ", path].concat())?)
    })
}

fn said<'a>(held: &'a Json, path: &str) -> Made<&'a str> {
    Ok(at(held, path)?.text().ok_or("not text")?)
}

fn counted(held: &Json, path: &str) -> Made<usize> {
    let number = at(held, path)?.whole().ok_or("not a number")?;
    Ok(usize::try_from(number)?)
}

fn items<'a>(held: &'a Json, name: &str, value: &str) -> Vec<&'a Json> {
    let all = held.get("items").map_or(&[][..], Json::list).iter();
    all.filter(|item| item.get(name).and_then(Json::text) == Some(value))
        .collect()
}

#[test]
fn graphs_nodes_pins_and_edges_are_listed_with_the_revision_of_the_file() -> Outcome {
    let door = door()?;
    let workspace = super::reader(&door.scratch)?;
    let graphs = ask(&workspace, "list_graphs", r#"{"path":"door.fwdoc"}"#)?;
    assert_eq!(said(&graphs, "document.path")?, "door.fwdoc");
    let bytes = fs::read(door.scratch.file("door.fwdoc"))?;
    assert_eq!(counted(&graphs, "document.revision.length")?, bytes.len());
    assert_eq!(said(&graphs, "document.revision.hash")?.len(), 16);
    assert_eq!(counted(&graphs, "total")?, 1);
    assert_eq!(said(&graphs, "items.0.name")?, "Main");
    assert_eq!(counted(&graphs, "items.0.nodes")?, 3);
    assert_eq!(counted(&graphs, "items.0.edges")?, 1);

    let graph = r#"{"path":"door.fwdoc","graph":0}"#;
    let nodes = ask(&workspace, "list_nodes", graph)?;
    assert_eq!(counted(&nodes, "total")?, 3);
    assert_eq!(counted(&nodes, "items.0.node")?, door.get);
    let count = door.count.to_string();
    assert_eq!(said(&nodes, "items.0.kind")?, ["get=", &count].concat());
    assert_eq!(counted(&nodes, "items.1.position.x")?, 300);

    let pins = ask(&workspace, "list_pins", graph)?;
    let outputs = items(&pins, "direction", "output");
    let value = outputs.first().ok_or("no output")?;
    assert_eq!(said(value, "pin")?, "value");
    assert_eq!(said(value, "type")?, "i64");
    let one = [
        r#"{"path":"door.fwdoc","graph":0,"node":"#,
        &door.get.to_string(),
        "}",
    ]
    .concat();
    let one = ask(&workspace, "list_pins", &one)?;
    assert_eq!(counted(&one, "total")?, 1);

    let edges = ask(&workspace, "list_edges", graph)?;
    assert_eq!(counted(&edges, "total")?, 1);
    assert_eq!(counted(&edges, "items.0.from.node")?, door.get);
    assert_eq!(counted(&edges, "items.0.to.node")?, door.fed);
    assert_eq!(said(&edges, "items.0.to.pin")?, "value");
    Ok(())
}

#[test]
fn symbols_and_nodes_are_described() -> Outcome {
    let door = door()?;
    let workspace = super::reader(&door.scratch)?;
    let symbols = ask(&workspace, "list_symbols", r#"{"path":"door.fwdoc"}"#)?;
    assert_eq!(counted(&symbols, "total")?, 2);
    let class = items(&symbols, "sort", "class");
    let class = class.first().ok_or("no class")?;
    assert_eq!(counted(class, "symbol")?, usize::try_from(door.class)?);

    let params = [
        r#"{"path":"door.fwdoc","symbol":"#,
        &door.count.to_string(),
        "}",
    ]
    .concat();
    let variable = ask(&workspace, "describe_symbol", &params)?;
    assert_eq!(said(&variable, "definition.sort")?, "variable");
    assert_eq!(said(&variable, "definition.type")?, "i64");
    let record = said(&variable, "definition.records.0")?;
    assert!(record.starts_with("variable "), "{record}");

    let params = [
        r#"{"path":"door.fwdoc","graph":0,"node":"#,
        &door.fed.to_string(),
        "}",
    ]
    .concat();
    let node = ask(&workspace, "describe_node", &params)?;
    let count = door.count.to_string();
    assert_eq!(said(&node, "definition.kind")?, ["set=", &count].concat());
    let inputs = at(&node, "definition.inputs")?.list();
    let value = inputs
        .iter()
        .find(|pin| pin.get("pin").and_then(Json::text) == Some("value"))
        .ok_or("no value pin")?;
    assert_eq!(counted(value, "connected.0.node")?, door.get);
    Ok(())
}

#[test]
fn references_are_searched_in_every_document_and_the_unread_ones_are_told() -> Outcome {
    let door = door()?;
    let workspace = super::reader(&door.scratch)?;
    let params = [
        r#"{"path":"door.fwdoc","symbol":"#,
        &door.count.to_string(),
        "}",
    ]
    .concat();
    let found = ask(&workspace, "find_references", &params)?;
    let roles: Vec<_> = at(&found, "items")?
        .list()
        .iter()
        .filter_map(|item| item.get("role").and_then(Json::text))
        .collect();
    assert_eq!(roles, ["declaration", "read", "write", "write"]);
    assert_eq!(said(&found, "unread.0.path")?, "torn.fwdoc");
    assert_eq!(said(&found, "unread.0.refusal.code")?, "unreadable");

    // A class is also used where another document imported it.
    let params = [
        r#"{"path":"door.fwdoc","symbol":"#,
        &door.class.to_string(),
        "}",
    ]
    .concat();
    let found = ask(&workspace, "find_references", &params)?;
    let away = items(&found, "path", "hall.fwdoc");
    let away = away.first().ok_or("the import is not found")?;
    assert_eq!(said(away, "role")?, "type");
    Ok(())
}

#[test]
fn diagnostics_are_read_as_codes_and_places() -> Outcome {
    let door = door()?;
    let workspace = super::reader(&door.scratch)?;
    let found = ask(&workspace, "read_diagnostics", r#"{"path":"door.fwdoc"}"#)?;
    let unconnected = items(&found, "code", "FW0004");
    assert_eq!(unconnected.len(), 1);
    let first = unconnected.first().ok_or("no finding")?;
    assert_eq!(said(first, "severity")?, "error");
    assert_eq!(counted(first, "node")?, door.bare);
    assert_eq!(said(first, "pin")?, "value");
    assert!(!said(first, "message")?.is_empty());
    // The same when another document has to be read to answer.
    let found = ask(&workspace, "read_diagnostics", r#"{"path":"hall.fwdoc"}"#)?;
    assert_eq!(said(&found, "unread.0.path")?, "torn.fwdoc");
    Ok(())
}

#[test]
fn long_lists_come_in_pages_that_say_what_is_left() -> Outcome {
    let door = door()?;
    let workspace = super::reader(&door.scratch)?;
    let first = r#"{"path":"door.fwdoc","graph":0,"limit":2}"#;
    let first = ask(&workspace, "list_nodes", first)?;
    assert_eq!(counted(&first, "total")?, 3);
    assert_eq!(at(&first, "items")?.list().len(), 2);
    assert_eq!(counted(&first, "next")?, 2);
    let revision = at(&first, "document.revision")?
        .write()
        .ok_or("unwritten")?;
    let rest = [
        r#"{"path":"door.fwdoc","graph":0,"limit":2,"offset":2,"revision":"#,
        &revision,
        "}",
    ]
    .concat();
    let rest = ask(&workspace, "list_nodes", &rest)?;
    assert_eq!(at(&rest, "items")?.list().len(), 1);
    assert_eq!(at(&rest, "next")?, &Json::Null);

    // Nobody is given less than was asked for without being told.
    let small = Limits {
        items: 2,
        ..Limits::default()
    };
    let small = super::reader(&door.scratch)?.limited(small);
    let graph = r#"{"path":"door.fwdoc","graph":0}"#;
    assert_eq!(counted(&ask(&small, "list_nodes", graph)?, "next")?, 2);
    let over = r#"{"path":"door.fwdoc","graph":0,"limit":3}"#;
    let code = refused(&small, &request("list_nodes", over));
    assert_eq!(code.as_deref(), Some("payload_too_large"));

    // A page of a file that changed since is not mixed with the earlier one.
    let text = fs::read_to_string(door.scratch.file("door.fwdoc"))?;
    let moved = text.replace("place 0 0 7", "place 0 1 7");
    assert_ne!(text, moved);
    fs::write(door.scratch.file("door.fwdoc"), moved)?;
    let stale = [
        r#"{"path":"door.fwdoc","graph":0,"revision":"#,
        &revision,
        "}",
    ]
    .concat();
    let code = refused(&workspace, &request("list_nodes", &stale));
    assert_eq!(code.as_deref(), Some("stale_revision"));
    Ok(())
}

#[test]
fn a_query_that_cannot_be_answered_is_refused_and_says_why() -> Outcome {
    let door = door()?;
    let workspace = super::reader(&door.scratch)?;
    let cases = [
        ("list_graphs", "{}", "malformed_request"),
        ("list_graphs", r#"{"path":1}"#, "malformed_request"),
        (
            "list_nodes",
            r#"{"path":"door.fwdoc"}"#,
            "malformed_request",
        ),
        (
            "list_graphs",
            r#"{"path":"door.fwdoc","graph":0}"#,
            "malformed_request",
        ),
        (
            "list_graphs",
            r#"{"path":"door.fwdoc","limit":0}"#,
            "malformed_request",
        ),
        (
            "list_graphs",
            r#"{"path":"door.fwdoc","offset":-1}"#,
            "malformed_request",
        ),
        (
            "list_graphs",
            r#"{"path":"door.fwdoc","revision":{}}"#,
            "malformed_request",
        ),
        (
            "list_graphs",
            r#"{"path":"../door.fwdoc"}"#,
            "outside_project",
        ),
        ("list_graphs", r#"{"path":"gone.fwdoc"}"#, "not_found"),
        ("list_graphs", r#"{"path":"torn.fwdoc"}"#, "unreadable"),
        (
            "list_nodes",
            r#"{"path":"door.fwdoc","graph":9}"#,
            "not_found",
        ),
        (
            "describe_node",
            r#"{"path":"door.fwdoc","graph":0,"node":99}"#,
            "not_found",
        ),
        (
            "describe_symbol",
            r#"{"path":"door.fwdoc","symbol":99}"#,
            "not_found",
        ),
        (
            "find_references",
            r#"{"path":"door.fwdoc","symbol":99}"#,
            "not_found",
        ),
    ];
    for (verb, params, code) in cases {
        let answered = refused(&workspace, &request(verb, params));
        assert_eq!(answered.as_deref(), Some(code), "{verb} {params}");
    }
    Ok(())
}
