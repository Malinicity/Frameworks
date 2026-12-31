//! The compilation verbs: what each permission admits, where a refusal of the
//! compiler is, the source map, and what is never done without trust.

use super::super::access::{Limits, Permission, Permissions, Toolchain, Workspace};
use super::super::contract::Verb;
use super::query::{Door, door};
use super::{Outcome, open, project, refused};
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::authoring::Authoring;
use visual::document::{DocumentId, encode};
use visual::graph::{GraphError, Literal, Session, SymbolId};
use visual::semantic::{Beat, Content, Dialogue, Held, Port, Row, Source, Structure, Table, Then};

type Made<T> = Result<T, Box<dyn Error>>;

const EVERY: [Permission; 4] = [
    Permission::Read,
    Permission::Compile,
    Permission::Execute,
    Permission::WriteArtifact,
];

fn request(verb: &str, params: &str) -> String {
    [
        r#"{"version":1,"id":"c","verb":""#,
        verb,
        r#"","params":"#,
        params,
        "}",
    ]
    .concat()
}

/// The whole answer and whether the command would end well.
fn answered(workspace: &Workspace, verb: &str, params: &str) -> Made<(Json, bool)> {
    let response = super::super::answer(workspace, request(verb, params).as_bytes());
    let written = response.write(workspace.limits().response);
    let held = parse_json(&written.text).ok_or("not JSON")?;
    Ok((held, written.done))
}

fn result(held: &Json) -> Made<&Json> {
    let receipt = held.get("receipt").ok_or("no receipt")?;
    Ok(receipt.get("result").ok_or("no result")?)
}

fn text<'a>(held: &'a Json, name: &str) -> Option<&'a str> {
    held.get(name).and_then(Json::text)
}

fn number(held: &Json, name: &str) -> Option<i64> {
    held.get(name).and_then(Json::whole)
}

fn compiler(scratch: &crate::storage::tests::Scratch) -> Made<Workspace> {
    open(scratch, Permissions::of(&[Permission::Compile]))
}

/// The project of `door`, with its torn document gone and, when `sound`, only
/// the hall, which compiles.
fn whole(sound: bool) -> Made<Door> {
    let door = door()?;
    fs::remove_file(door.scratch.file("torn.fwdoc"))?;
    if sound {
        let held = super::project()?;
        let text = fs::read(held.file("rules").join("door.fwdoc"))?;
        fs::remove_file(door.scratch.file("hall.fwdoc"))?;
        fs::write(door.scratch.file("door.fwdoc"), text)?;
    }
    Ok(door)
}

#[test]
fn a_broken_manifest_refuses_an_api_compile_and_an_editor_build() -> Outcome {
    let door = whole(true)?;
    fs::write(door.scratch.file("items.gdextension"), "")?;
    fs::write(door.scratch.file("items.fwext"), "no manifest\n")?;
    let code = refused(&compiler(&door.scratch)?, &request("compile", "{}"));
    assert_eq!(code.as_deref(), Some("invalid_manifest"));

    // The build of the editor stops at it before the engine is asked anything.
    let making = crate::studio::Making {
        state: door.scratch.file("state"),
        project: door.scratch.path().to_path_buf(),
        engine: door.scratch.file("no-engine.exe"),
        profile: builder::Profile::Debug,
        consent: crate::studio::Consent::Unasked,
        warrant: None,
    };
    let folder = crate::studio::Folder::of(&making.project).ok_or("no folder")?;
    let finished = making.built(&folder, &Arc::default())?;
    assert!(finished.candidate.is_none());
    let said: Vec<_> = finished
        .lines
        .iter()
        .map(|line| line.text.as_str())
        .collect();
    assert!(
        said.iter().any(|line| line.contains("items.fwext")),
        "{said:?}"
    );
    Ok(())
}

#[test]
fn each_verb_takes_the_permissions_of_what_it_does() -> Outcome {
    let scratch = project()?;
    let cases: [(&str, &[Permission]); 3] = [
        ("compile", &[Permission::Compile]),
        ("build", &[Permission::Compile, Permission::Execute]),
        (
            "publish",
            &[
                Permission::Compile,
                Permission::Execute,
                Permission::WriteArtifact,
            ],
        ),
    ];
    for (verb, needed) in cases {
        for missing in needed {
            let given: Vec<_> = EVERY.into_iter().filter(|one| one != missing).collect();
            let workspace = open(&scratch, Permissions::of(&given))?;
            let code = refused(&workspace, &request(verb, "{}"));
            assert_eq!(
                code.as_deref(),
                Some("permission_denied"),
                "{verb} {missing:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn a_document_held_by_two_files_is_refused_with_both_names() -> Outcome {
    let door = whole(true)?;
    fs::copy(
        door.scratch.file("door.fwdoc"),
        door.scratch.file("spare.fwdoc"),
    )?;
    let (held, done) = answered(&compiler(&door.scratch)?, "compile", "{}")?;
    assert!(!done);
    let said = held.write().ok_or("not written")?;
    for part in ["FC0020", "door.fwdoc", "spare.fwdoc"] {
        assert!(said.contains(part), "{part} is not in {said}");
    }
    Ok(())
}

#[test]
fn a_refusal_of_the_compiler_is_at_its_document_graph_node_and_pin() -> Outcome {
    let door = whole(false)?;
    let (held, done) = answered(&compiler(&door.scratch)?, "compile", "{}")?;
    assert!(!done, "a program that does not compile is not success");
    assert_eq!(text(&held, "outcome"), Some("failed"));
    let held = result(&held)?;
    assert_eq!(held.get("compiles"), Some(&Json::Bool(false)));
    assert_eq!(held.get("content_hash"), Some(&Json::Null));
    let refusals = held.get("refusals").ok_or("no refusals")?.list();
    let bare = i64::try_from(door.bare)?;
    let at = refusals
        .iter()
        .find(|held| number(held, "node") == Some(bare));
    let at = at.ok_or("nothing is said of the node")?;
    assert_eq!(text(at, "code"), Some("FW0004"));
    let document = text(at, "document");
    assert_eq!(document, Some("0000000000000000000000000000000d"));
    assert_eq!(number(at, "graph"), Some(0));
    assert_eq!(text(at, "pin"), Some("value"));
    Ok(())
}

#[test]
fn a_program_is_answered_with_its_hash_and_its_source_map_in_pages() -> Outcome {
    let door = whole(true)?;
    let workspace = compiler(&door.scratch)?;
    let (held, done) = answered(&workspace, "compile", r#"{"limit":2}"#)?;
    assert!(done, "{:?}", held.write());
    let held = result(&held)?;
    assert_eq!(held.get("compiles"), Some(&Json::Bool(true)));
    assert_eq!(text(held, "target"), Some("game"));
    let hash = text(held, "content_hash").ok_or("no hash")?;
    assert_eq!(hash.len(), 16);
    assert!(!held.get("files").ok_or("no files")?.list().is_empty());
    let map = held.get("source_map").ok_or("no map")?;
    let total = number(map, "total").ok_or("no total")?;
    let spans = map.get("spans").ok_or("no spans")?.list();
    assert_eq!(spans.len(), usize::try_from(total.min(2))?);
    let (again, _) = answered(&workspace, "compile", "{}")?;
    assert_eq!(text(result(&again)?, "content_hash"), Some(hash));
    // Tools are another target, and this project has none.
    let code = refused(&workspace, &request("compile", r#"{"target":"tools"}"#));
    assert_eq!(code.as_deref(), Some("not_found"));
    let code = refused(&workspace, &request("compile", r#"{"target":"linux"}"#));
    assert_eq!(code.as_deref(), Some("malformed_request"));
    assert!(!door.scratch.file("frameworks_generated").exists());
    Ok(())
}

#[test]
fn nothing_runs_without_trust_or_an_engine_or_after_cancellation() -> Outcome {
    let door = whole(true)?;
    let engine = door.scratch.file("engine.exe");
    fs::write(&engine, "never started")?;
    let preferences = door.scratch.file("preferences.txt");
    let with = |godot, trust, cancelled| -> Made<Workspace> {
        let toolchain = Toolchain {
            godot,
            trust,
            preferences: Some(preferences.clone()),
            cancel: Arc::new(AtomicBool::new(cancelled)),
            state: Some(door.scratch.file("state")),
        };
        Ok(open(&door.scratch, Permissions::of(&EVERY))?.with(toolchain))
    };
    let release = r#"{"profile":"release"}"#;
    for verb in ["build", "publish"] {
        let ask = request(verb, release);
        let code = refused(&with(Some(engine.clone()), false, false)?, &ask);
        assert_eq!(code.as_deref(), Some("untrusted_project"), "{verb}");
        let code = refused(&with(None, true, false)?, &ask);
        assert_eq!(code.as_deref(), Some("not_found"), "{verb}");
        let code = refused(&with(Some(engine.clone()), true, true)?, &ask);
        assert_eq!(code.as_deref(), Some("cancelled"), "{verb}");
    }
    let code = refused(&with(None, false, true)?, &request("compile", "{}"));
    assert_eq!(code.as_deref(), Some("cancelled"));
    assert!(!preferences.exists());
    assert!(!door.scratch.file("frameworks_generated").exists());
    Ok(())
}

/// With the real engine and Cargo: run by name, it takes minutes.
#[test]
#[ignore = "builds the game library with the engine"]
fn a_build_without_a_window_retires_the_old_translation_table() -> Outcome {
    let door = whole(true)?;
    let line = Beat::Say {
        speaker: 0,
        text: "Well met.".into(),
        then: Then::End,
    };
    let session = Session::new(16, 16).map_err(GraphError::message)?;
    let graphs = [(Box::from("Main"), session)];
    let authoring = Authoring::new(DocumentId::new(0xD1A), graphs);
    let held = authoring.map_err(|error| error.message())?;
    let mut held = held.snapshot().map_err(|error| error.message())?;
    held.next_symbol = 96_101;
    held.symbols.contents.push(Content {
        id: SymbolId::new(96_100),
        name: "greeting".into(),
        what: Held::Dialogue(Dialogue { beats: vec![line] }),
    });
    let written = encode(&held).map_err(|error| error.problem.message())?;
    fs::write(door.scratch.file("talk.fwdoc"), written)?;
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let toolchain = Toolchain {
        godot: Some(engine.into()),
        trust: true,
        preferences: None,
        cancel: Arc::new(AtomicBool::new(false)),
        state: Some(door.scratch.file("state")),
    };
    let settings = door.scratch.file("project.godot");
    let mut listed = fs::read_to_string(&settings)?;
    listed.push_str("\n[internationalization]\n\nlocale/translations=PackedStringArray(\"res://dialogue_lines.en.translation\")\n");
    fs::write(&settings, listed)?;
    let table = door.scratch.file("dialogue_lines.csv");
    fs::write(&table, "keys,en\n")?;
    let workspace = open(&door.scratch, Permissions::of(&EVERY))?.with(toolchain);
    let (held, _) = answered(&workspace, "build", r#"{"profile":"debug"}"#)?;
    let said = held.write().ok_or("no answer")?;
    assert!(said.contains("is no longer read"), "{said}");
    let listed = fs::read_to_string(&settings)?;
    assert!(!listed.contains("dialogue_lines."), "{listed}");
    assert_eq!(fs::read_to_string(&table)?, "keys,en\n");
    Ok(())
}

/// With the real engine and Cargo: run by name, it takes minutes.
#[test]
#[ignore = "builds the game library with the engine"]
fn cancellation_stops_a_build_that_has_started() -> Outcome {
    let door = whole(true)?;
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let cancel = Arc::new(AtomicBool::new(false));
    let toolchain = Toolchain {
        godot: Some(engine.into()),
        trust: true,
        preferences: None,
        cancel: Arc::clone(&cancel),
        state: Some(door.scratch.file("state")),
    };
    let workspace = open(&door.scratch, Permissions::of(&EVERY))?.with(toolchain);
    let after = std::time::Duration::from_secs(20);
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(after);
        cancel.store(true, std::sync::atomic::Ordering::Release);
    });
    let started = std::time::Instant::now();
    let (held, _) = answered(&workspace, "publish", r#"{"profile":"debug"}"#)?;
    let took = started.elapsed();
    stopper.join().map_err(|_| "not stopped")?;
    let code = held.get("refusal").and_then(|held| text(held, "code"));
    assert_eq!(code, Some("cancelled"), "{:?}", held.write());
    assert!(
        took < after + std::time::Duration::from_secs(30),
        "{took:?}"
    );
    assert!(!door.scratch.file("frameworks_generated").exists());
    Ok(())
}

#[test]
fn the_usage_names_every_verb_and_flag() {
    let usage = super::super::USAGE;
    for verb in Verb::ALL {
        assert!(usage.contains(verb.name()), "{}", verb.name());
    }
    for flag in super::super::cli::flags() {
        assert!(usage.contains(flag), "{flag}");
    }
    // The limits of a session are not changed by naming them.
    assert_eq!(Limits::default().items, 500);
}

#[test]
fn a_refusal_of_a_row_names_its_table_and_row() -> Outcome {
    let door = whole(true)?;
    let session = Session::new(16, 16).map_err(GraphError::message)?;
    let authoring = Authoring::new(DocumentId::new(0xAB1), [(Box::from("Main"), session)]);
    let held = authoring.map_err(|error| error.message())?;
    let mut held = held.snapshot().map_err(|error| error.message())?;
    held.next_symbol = 96_200;
    let field = |id, name: &str| Port {
        id: SymbolId::new(id),
        name: name.into(),
        default: Literal::Text("".into()),
    };
    held.symbols.structures.push(Structure {
        id: SymbolId::new(96_100),
        name: "Ability".into(),
        version: 0,
        fields: Vec::from([field(96_101, "Effect"), field(96_102, "Graph")]),
        row_links: Vec::new(),
        source: Source::Here,
    });
    held.symbols.contents.push(Content {
        id: SymbolId::new(96_103),
        name: "Abilities".into(),
        what: Held::Table(Table {
            of: SymbolId::new(96_100),
            rows: Vec::from([Row {
                name: "Strike".into(),
                value: Literal::Record {
                    of: SymbolId::new(96_100),
                    fields: Box::default(),
                },
            }]),
            source: Source::Here,
        }),
    });
    // The rules of the game, which the rows of abilities are part of.
    held.symbols.structures.push(Structure {
        id: SymbolId::new(96_110),
        name: "Tag".into(),
        version: 0,
        fields: Vec::new(),
        row_links: Vec::new(),
        source: Source::Here,
    });
    held.symbols.contents.push(Content {
        id: SymbolId::new(96_111),
        name: "Tags".into(),
        what: Held::Table(Table {
            of: SymbolId::new(96_110),
            rows: Vec::from([Row {
                name: "Event.Strike".into(),
                value: Literal::Record {
                    of: SymbolId::new(96_110),
                    fields: Box::default(),
                },
            }]),
            source: Source::Here,
        }),
    });
    let written = encode(&held).map_err(|error| error.problem.message())?;
    fs::write(door.scratch.file("abilities.fwdoc"), written)?;
    let (held, done) = answered(&compiler(&door.scratch)?, "compile", "{}")?;
    assert!(!done);
    let refusals = result(&held)?.get("refusals").ok_or("no refusals")?.list();
    let at = refusals.first().ok_or("no refusal")?;
    assert_eq!(text(at, "code"), Some("FC0033"));
    let document = text(at, "document");
    assert_eq!(document, Some("00000000000000000000000000000ab1"));
    assert_eq!(number(at, "symbol"), Some(96_103));
    let row = at.get("row").ok_or("no row")?;
    assert_eq!(text(row, "table"), Some("Abilities"));
    assert_eq!(text(row, "name"), Some("Strike"));
    assert_eq!(number(row, "number"), Some(1));
    let message = text(at, "message").ok_or("no message")?;
    assert!(
        message.ends_with("of table Abilities, row Strike"),
        "{message}"
    );
    Ok(())
}
