//! `editor mcp` run as the program and spoken to as a client of the protocol
//! does: both eras of it, the tools and their permissions, edits, and input
//! that is wrong.

mod cancel;
mod client;

use builder::Json;
use client::{META, Outcome, code, desk, named, request, whole};
use std::fs;

const READS: [&str; 18] = [
    "describe_project",
    "list_graphs",
    "list_symbols",
    "list_nodes",
    "list_node_kinds",
    "list_catalog",
    "describe_catalog",
    "list_pins",
    "list_edges",
    "describe_node",
    "describe_symbol",
    "find_references",
    "search_project",
    "trace_impact",
    "find_path",
    "read_diagnostics",
    "validate",
    "diff",
];
const WRITES: [&str; 12] = [
    "create_document",
    "edit_document",
    "edit_documents",
    "recover",
    "delete_document",
    "move_document",
    "compile",
    "build",
    "publish",
    "export",
    "list_tools",
    "run_tool",
];
/// What was added after them, in the order of the list.
const LATER: [&str; 20] = [
    "run_game",
    "debug_game",
    "sync_catalog",
    "read_source",
    "write_source",
    "read_settings",
    "change_settings",
    "create_project",
    "list_assets",
    "read_drafts",
    "inspect_scene",
    "compose_scene",
    "create_scene",
    "undo_scene",
    "read_import_options",
    "change_import_options",
    "run_tests",
    "list_unused_assets",
    "delete_assets",
    "import_file",
];
/// The ones of those that only read.
const LATER_READS: [&str; 7] = [
    "read_source",
    "read_settings",
    "list_assets",
    "read_drafts",
    "inspect_scene",
    "read_import_options",
    "list_unused_assets",
];

/// The names of the tools a list holds, each with a closed, versioned schema.
fn tools(held: &Json) -> Result<Vec<&str>, &'static str> {
    let listed = held.get("result").and_then(|result| result.get("tools"));
    let mut names = Vec::new();
    for tool in listed.ok_or("no tools")?.list() {
        let name = tool.get("name").and_then(Json::text).ok_or("no name")?;
        let said = tool.get("description").and_then(Json::text);
        assert!(said.is_some_and(|said| !said.is_empty()), "{name}");
        let schema = tool.get("inputSchema").ok_or("no schema")?;
        assert_eq!(schema.get("type").and_then(Json::text), Some("object"));
        let closed = schema.get("additionalProperties").and_then(Json::boolean);
        assert_eq!(closed, Some(false), "{name}");
        let version = ["urn:frameworks:tool:", name, ":1"].concat();
        assert_eq!(schema.get("$id").and_then(Json::text), Some(&*version));
        names.push(name);
    }
    Ok(names)
}

#[test]
fn both_eras_are_spoken_and_only_what_was_granted_is_listed() -> Outcome {
    let desk = desk("eras")?;
    let mut server = desk.serve(&[])?;

    let found = server.ask(1, "server/discover", "")?;
    let result = found.get("result").ok_or("no result")?;
    let versions = result.get("supportedVersions").ok_or("no versions")?.list();
    let versions: Vec<_> = versions.iter().filter_map(Json::text).collect();
    assert_eq!(versions, ["2026-07-28", "2025-11-25"]);
    assert_eq!(
        result.get("resultType").and_then(Json::text),
        Some("complete")
    );
    assert!(
        result
            .get("capabilities")
            .and_then(|held| held.get("tools"))
            .is_some()
    );
    assert!(whole(result, "ttlMs").is_some());
    assert!(result.get("cacheScope").and_then(Json::text).is_some());

    let listed = server.ask(2, "tools/list", "")?;
    let reads = [&READS[..], &LATER_READS[..]].concat();
    assert_eq!(tools(&listed)?, reads);

    server.send(&request(3, "tools/list", "").replace("2026-07-28", "1900-01-01"))?;
    let refused = server.next()?;
    assert_eq!(code(&refused), Some(-32022));
    let data = refused.get("error").and_then(|held| held.get("data"));
    assert!(data.and_then(|held| held.get("supported")).is_some());

    server.send(r#"{"jsonrpc":"2.0","id":4,"method":"tools/list"}"#)?;
    assert_eq!(code(&server.next()?), Some(-32602));
    let bare = r#"{"jsonrpc":"2.0","id":5,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#;
    server.send(bare)?;
    assert_eq!(code(&server.next()?), Some(-32602));

    // The handshake of the revision before, which a client may still open with.
    server.send(r#"{"jsonrpc":"2.0","id":"a","method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#)?;
    let opened = server.next()?;
    let result = opened.get("result").ok_or("no result")?;
    let version = result.get("protocolVersion").and_then(Json::text);
    assert_eq!(version, Some("2025-11-25"));
    assert!(
        result
            .get("capabilities")
            .and_then(|held| held.get("tools"))
            .is_some()
    );
    assert!(result.get("serverInfo").is_some());
    server.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)?;
    // A notification is not answered: what comes next is the ping.
    server.send(r#"{"jsonrpc":"2.0","id":6,"method":"ping"}"#)?;
    let pong = server.next()?;
    assert_eq!(whole(&pong, "id"), Some(6));
    assert_eq!(pong.get("result"), Some(&Json::Object(Vec::new())));
    server.send(r#"{"jsonrpc":"2.0","id":7,"method":"tools/list"}"#)?;
    assert_eq!(tools(&server.next()?)?, reads);
    server.send(r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"describe_project","arguments":{}}}"#)?;
    let told = client::Told::of(&server.next()?)?;
    assert!(!told.error);
    assert!(told.result().is_ok());

    assert_eq!(server.close()?, Some(0));
    Ok(())
}

#[test]
fn every_tool_is_listed_to_a_session_that_was_given_everything() -> Outcome {
    let desk = desk("all")?;
    let mut server = desk.serve(&["--allow-all"])?;
    let listed = server.ask(1, "tools/list", "")?;
    let every = [&READS[..], &WRITES[..], &LATER[..]].concat();
    assert_eq!(tools(&listed)?, every);
    assert_eq!(server.close()?, Some(0));
    Ok(())
}

const AUTHOR: &str = r#","edits":[
{"op":"configure","library":"Doors"},
{"op":"add_symbol","sort":"class","name":"Door","as":"door"},
{"op":"add_symbol","sort":"variable","name":"count","type":"i64","value":"i64 3","owner":"@door","as":"count"},
{"op":"add_symbol","sort":"function","name":"open","owner":"@door","as":"open"},
{"op":"add_node","graph":"@open","kind":"set=@count","x":360,"y":120,"as":"write"},
{"op":"connect","graph":"@open","from":{"node":0,"pin":"next"},"to":{"node":"@write","pin":"enter"}}]}"#;

#[test]
fn edits_need_the_permission_and_the_confirmation_and_failures_are_errors() -> Outcome {
    let desk = desk("edits")?;
    let file = desk.game().join("door.fwdoc");
    let new = r#"{"path":"door.fwdoc","graph":"Main"}"#;

    let mut reader = desk.serve(&[])?;
    let told = reader.call(1, "create_document", new)?;
    assert_eq!(told.refusal(), Some("permission_denied"));
    assert!(!file.exists());
    assert_eq!(reader.close()?, Some(0));

    let mut server = desk.serve(&["--allow-edit", "--allow-compile"])?;
    let made = server.call(1, "create_document", new)?;
    assert!(!made.error, "{:?}", made.answer.write());
    let at = made.revision()?;
    let edit = [
        r#"{"path":"door.fwdoc","upgrade":true,"revision":"#,
        &at,
        AUTHOR,
    ]
    .concat();
    let authored = server.call(2, "edit_document", &edit.replace('\n', ""))?;
    assert!(!authored.error, "{:?}", authored.answer.write());

    // The same request again is made from a revision that is gone.
    let told = server.call(3, "edit_document", &edit.replace('\n', ""))?;
    assert_eq!(told.refusal(), Some("stale_revision"));

    let symbols = server.call(4, "list_symbols", r#"{"path":"door.fwdoc"}"#)?;
    let items = symbols.result()?.get("items").ok_or("no items")?.list();
    let count = items
        .iter()
        .find(|item| item.get("name").and_then(Json::text) == Some("count"));
    let count = count
        .and_then(|item| item.get("symbol"))
        .and_then(Json::write);
    let remove = [
        r#"{"path":"door.fwdoc","revision":"#,
        &authored.revision()?,
        r#","edits":[{"op":"remove_symbol","symbol":"#,
        &count.ok_or("no variable")?,
        "}]",
    ]
    .concat();
    let before = fs::read(&file)?;
    let told = server.call(5, "edit_document", &[&remove, "}"].concat())?;
    assert_eq!(told.refusal(), Some("confirmation_required"));
    assert_eq!(fs::read(&file)?, before);
    let told = server.call(
        6,
        "edit_document",
        &[&remove, r#","confirm":true}"#].concat(),
    )?;
    assert!(!told.error, "{:?}", told.answer.write());
    assert_ne!(fs::read(&file)?, before);

    let outside = server.call(7, "list_graphs", r#"{"path":"../door.fwdoc"}"#)?;
    assert_eq!(outside.refusal(), Some("outside_project"));
    let older = server.call(8, "describe_project", r#"{"version":2}"#)?;
    assert_eq!(older.refusal(), Some("unsupported_version"));
    let unknown = server.call(9, "describe_project", r#"{"shell":"x"}"#)?;
    assert_eq!(unknown.refusal(), Some("malformed_request"));
    // What does not compile is an error with its receipt, not a success.
    let at = server.call(10, "list_graphs", r#"{"path":"door.fwdoc"}"#)?;
    assert!(!at.error);
    let open = [
        r#"{"path":"door.fwdoc","revision":"#,
        &server
            .call(11, "validate", r#"{"path":"door.fwdoc"}"#)?
            .revision()?,
        r#","edits":[{"op":"add_node","graph":0,"kind":"branch"}]}"#,
    ]
    .concat();
    let added = server.call(12, "edit_document", &open)?;
    assert!(!added.error, "{:?}", added.answer.write());
    assert_eq!(server.close()?, Some(0));
    Ok(())
}

#[test]
fn a_graph_that_does_not_compile_is_an_error_that_says_where() -> Outcome {
    let desk = desk("broken")?;
    let mut server = desk.serve(&["--allow-edit", "--allow-compile"])?;
    let made = server.call(1, "create_document", r#"{"path":"door.fwdoc"}"#)?;
    let edit = [
        r#"{"path":"door.fwdoc","upgrade":true,"revision":"#,
        &made.revision()?,
        AUTHOR,
    ]
    .concat();
    let authored = server.call(2, "edit_document", &edit.replace('\n', ""))?;
    assert!(!authored.error, "{:?}", authored.answer.write());
    let told = server.call(3, "compile", "{}")?;
    assert!(told.error);
    let outcome = told.answer.get("outcome").and_then(Json::text);
    assert_eq!(outcome, Some("failed"));
    let refusals = told.result()?.get("refusals").ok_or("no refusals")?;
    assert!(!refusals.list().is_empty());
    assert_eq!(server.close()?, Some(0));
    Ok(())
}

#[test]
fn input_that_is_wrong_is_refused_and_the_server_goes_on() -> Outcome {
    let desk = desk("input")?;
    let mut server = desk.serve(&[])?;
    let deep = "[".repeat(100_000);
    let big = [
        r#"{"jsonrpc":"2.0","id":1,"method":""#,
        &"a".repeat(2 << 20),
        "\"}",
    ]
    .concat();
    for (line, expected) in [
        ("garbage".as_bytes(), -32700),
        (&[0xff, 0xfe, 0x00][..], -32700),
        (deep.as_bytes(), -32700),
        (big.as_bytes(), -32600),
        (b"[]", -32600),
        (b"7", -32600),
        (br#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#, -32600),
        (br#"{"jsonrpc":"2.0","id":1.5,"method":"ping"}"#, -32600),
        (br#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#, -32600),
        (
            br#"{"jsonrpc":"2.0","id":1,"id":2,"method":"ping"}"#,
            -32600,
        ),
        (br#"{"jsonrpc":"2.0","id":1,"method":7}"#, -32600),
    ] {
        server.send_bytes(line)?;
        let said = server.next()?;
        assert_eq!(code(&said), Some(expected), "{:?}", said.write());
    }
    assert_eq!(code(&server.ask(2, "resources/list", "")?), Some(-32601));
    let unlisted = server.ask(3, "tools/call", &named("run_shell", "{}"))?;
    assert_eq!(code(&unlisted), Some(-32602));
    let unnamed = server.ask(4, "tools/call", r#""arguments":{}"#)?;
    assert_eq!(code(&unnamed), Some(-32602));
    let listed = server.ask(
        5,
        "tools/call",
        r#""name":"describe_project","arguments":[]"#,
    )?;
    assert_eq!(code(&listed), Some(-32602));

    // A number that is not written as JSON writes one, and a name given twice.
    for (id, arguments) in [(7, r#"{"offset":+1}"#), (8, r#"{"path":"a","path":"b"}"#)] {
        let said = server.ask(id, "tools/call", &named("list_graphs", arguments))?;
        assert_eq!(code(&said), Some(-32602), "{:?}", said.write());
    }

    // None of these is answered: a blank line, notifications, a response, and a
    // call that asks for no answer.
    server.send("")?;
    server.send(r#"{"jsonrpc":"2.0","method":"notifications/unknown"}"#)?;
    server.send(
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":99}}"#,
    )?;
    server.send(r#"{"jsonrpc":"2.0","method":"notifications/cancelled"}"#)?;
    // Not even a notification whose parameters are no object.
    for params in ["[1]", "1", "null", r#""x""#] {
        let held = [
            r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":"#,
            params,
            "}",
        ];
        server.send(&held.concat())?;
    }
    server.send(r#"{"jsonrpc":"2.0","id":9,"result":{}}"#)?;
    let quiet = [
        r#"{"jsonrpc":"2.0","method":"tools/call","params":{"#,
        META,
        ",",
        &named("describe_project", "{}"),
        "}}",
    ]
    .concat();
    server.send(&quiet)?;
    let told = server.call(6, "describe_project", "{}")?;
    assert!(!told.error);
    assert_eq!(server.close()?, Some(0));
    Ok(())
}
