use super::access::{Limits, Permission, Permissions, Workspace};
use super::cli;
use super::contract::{Code, DocumentStamp, Receipt, Revision, VERSION};
use super::project::read_document;
use crate::storage::tests::Scratch;
use builder::{Json, parse_json};
use std::error::Error;
use std::ffi::OsString;
use std::fs;
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph, encode};
use visual::graph::GraphData;

mod asset_files;
mod borrowed;
mod catalog;
mod compile;
mod dialogs;
mod display;
mod exported;
mod first;
mod images;
mod importing;
mod inherited;
mod nodes;
mod project;
mod query;
mod reach;
mod references;
mod scene;
mod skill;
mod states;
mod timelines;

type Outcome = Result<(), Box<dyn Error>>;

const DESCRIBE: &str = r#"{"version":1,"id":"7","verb":"describe_project"}"#;

#[test]
fn a_proposal_is_told_apart_by_what_it_would_write() {
    let written = |after: &[u8]| {
        let file = builder::Replace {
            path: String::from("top.tscn"),
            before: b"held".to_vec(),
            after: after.to_vec(),
        };
        super::tools::digest("Rename", &[], &[], (&[], &[file]))
    };
    assert_eq!(written(b"seen"), written(b"seen"));
    assert_ne!(written(b"seen"), written(b"else"));
}

/// The text of a document with one empty graph.
fn document(id: u128) -> Result<String, Box<dyn Error>> {
    let graph = NamedGraph {
        id: GraphId::new(0),
        name: "Main".into(),
        data: GraphData::default(),
    };
    let held = DocumentData::new(DocumentId::new(id), vec![graph]);
    Ok(encode(&held).map_err(|_| "not encoded")?)
}

/// A project with a manifest, one sound document and one that is not.
fn project() -> Result<Scratch, Box<dyn Error>> {
    let scratch = Scratch::new()?;
    fs::write(scratch.file("project.godot"), "config_version=5\n")?;
    let manifest = "frameworks-project 1\nentry rules/door.fwdoc\n";
    fs::write(scratch.file("Game.fwks"), manifest)?;
    fs::create_dir(scratch.file("rules"))?;
    fs::write(scratch.file("rules").join("door.fwdoc"), document(0xABC)?)?;
    fs::write(scratch.file("torn.fwdoc"), "no document")?;
    Ok(scratch)
}

fn open(scratch: &Scratch, permissions: Permissions) -> Result<Workspace, Box<dyn Error>> {
    Ok(Workspace::open(scratch.path(), permissions).map_err(|refused| refused.message)?)
}

fn reader(scratch: &Scratch) -> Result<Workspace, Box<dyn Error>> {
    open(scratch, Permissions::of(&[Permission::Read]))
}

/// The code of the refusal the request is answered with.
fn refused(workspace: &Workspace, request: &str) -> Option<String> {
    let response = super::answer(workspace, request.as_bytes());
    let written = parse_json(&response.write(workspace.limits().response).text)?;
    assert_eq!(written.get("outcome")?.text(), Some("refused"));
    let code = written.get("refusal")?.get("code")?.text()?;
    Some(code.to_owned())
}

#[test]
fn a_project_is_described_with_the_identity_and_revision_of_each_document() -> Outcome {
    let scratch = project()?;
    let workspace = reader(&scratch)?;
    let response = super::answer(&workspace, DESCRIBE.as_bytes());
    let Ok(Receipt::Project(held)) = &response.outcome else {
        return Err("not described".into());
    };
    assert_eq!(held.manifest.as_deref(), Some("Game.fwks"));
    assert_eq!(held.entry.as_deref(), Some("rules/door.fwdoc"));
    let bytes = fs::read(scratch.file("rules").join("door.fwdoc"))?;
    let stamp = DocumentStamp {
        id: DocumentId::new(0xABC),
        path: String::from("rules/door.fwdoc"),
        revision: Revision::of(&bytes),
    };
    let [sound, torn] = held.documents.as_slice() else {
        return Err("two documents".into());
    };
    assert_eq!(sound.read.as_ref().ok(), Some(&stamp));
    assert_eq!(torn.path, "torn.fwdoc");
    assert_eq!(
        torn.read.as_ref().err().map(|why| why.code),
        Some(Code::Unreadable)
    );

    let written = response.write(workspace.limits().response);
    assert!(written.done);
    let written = parse_json(&written.text).ok_or("not JSON")?;
    assert_eq!(written.get("version").and_then(Json::whole), Some(1));
    assert_eq!(VERSION, 1);
    assert_eq!(written.get("id").and_then(Json::text), Some("7"));
    assert_eq!(written.get("outcome").and_then(Json::text), Some("done"));
    let receipt = written.get("receipt").ok_or("no receipt")?;
    let verb = receipt.get("verb").and_then(Json::text);
    assert_eq!(verb, Some("describe_project"));
    let listed = receipt.get("result").and_then(|held| held.get("documents"));
    let first = listed.and_then(|held| held.list().first());
    let first = first.ok_or("no documents")?;
    let id = first.get("document").and_then(Json::text);
    assert_eq!(id, Some("00000000000000000000000000000abc"));
    let revision = first.get("revision").ok_or("no revision")?;
    assert_eq!(Revision::read(revision), Some(stamp.revision));
    Ok(())
}

#[test]
fn a_revision_that_is_no_longer_the_files_is_refused() -> Outcome {
    let scratch = project()?;
    let workspace = reader(&scratch)?;
    let read = || read_document(&workspace, "rules/door.fwdoc").map_err(|why| why.message);
    let (before, _) = read()?;
    assert!(before.expect(before.revision).is_ok());
    fs::write(scratch.file("rules").join("door.fwdoc"), document(0xABD)?)?;
    let (now, _) = read()?;
    let why = now.expect(before.revision).err().map(|why| why.code);
    assert_eq!(why, Some(Code::StaleRevision));
    let twice = r#"{"length":1,"length":2,"hash":"0000000000000000"}"#;
    for not_one in [
        "{}",
        r#"{"length":1,"hash":"xyz"}"#,
        r#"{"length":1}"#,
        twice,
    ] {
        let not_one = parse_json(not_one).ok_or("not JSON")?;
        assert_eq!(Revision::read(&not_one), None);
    }
    Ok(())
}

#[test]
fn a_request_is_refused_for_what_is_wrong_with_it_and_says_which() -> Outcome {
    let scratch = project()?;
    let workspace = reader(&scratch)?;
    let cases = [
        ("", "malformed_request"),
        ("[]", "malformed_request"),
        (
            r#"{"id":"1","verb":"describe_project"}"#,
            "malformed_request",
        ),
        (r#"{"version":2,"id":"1","shape":0}"#, "unsupported_version"),
        (
            r#"{"version":1,"verb":"describe_project"}"#,
            "malformed_request",
        ),
        (
            r#"{"version":1,"id":"","verb":"describe_project"}"#,
            "malformed_request",
        ),
        (
            r#"{"version":1,"id":"1","verb":"delete_all"}"#,
            "unknown_verb",
        ),
        (
            r#"{"version":1,"id":"1","verb":"describe_project","also":1}"#,
            "malformed_request",
        ),
        (
            r#"{"version":1,"id":"1","id":"2","verb":"describe_project"}"#,
            "malformed_request",
        ),
        (
            r#"{"version":1,"id":"1","verb":"describe_project","params":{"deep":true}}"#,
            "malformed_request",
        ),
    ];
    for (request, code) in cases {
        assert_eq!(
            refused(&workspace, request).as_deref(),
            Some(code),
            "{request}"
        );
    }
    // Permissions are separate: none of the others lets a project be read.
    for other in [
        Permission::Edit,
        Permission::Compile,
        Permission::WriteArtifact,
        Permission::Execute,
    ] {
        let workspace = open(&scratch, Permissions::of(&[other]))?;
        let code = refused(&workspace, DESCRIBE);
        assert_eq!(code.as_deref(), Some("permission_denied"), "{other:?}");
    }
    Ok(())
}

#[test]
fn a_name_given_twice_among_the_arguments_or_in_a_revision_is_refused() -> Outcome {
    let scratch = project()?;
    let workspace = open(
        &scratch,
        Permissions::of(&[Permission::Compile, Permission::Execute]),
    )?;
    for request in [
        r#"{"version":1,"id":"1","verb":"run_tool","params":{"class":"A","function":"b","arguments":{"n":"1","n":"2"}}}"#,
        r#"{"version":1,"id":"1","verb":"list_graphs","params":{"path":"rules/door.fwdoc","revision":{"length":1,"length":2,"hash":"0000000000000000"}}}"#,
    ] {
        let workspace = match request.contains("list_graphs") {
            true => &reader(&scratch)?,
            false => &workspace,
        };
        let code = refused(workspace, request);
        assert_eq!(code.as_deref(), Some("malformed_request"), "{request}");
    }
    Ok(())
}

/// `debug_game` is driven as `run_game` is, so that a breakpoint that needs
/// play can be reached: what is wrong in `input` is said, and `scene` is taken.
#[test]
fn debug_game_takes_the_scene_and_the_input_of_run_game() -> Outcome {
    let scratch = project()?;
    let permissions = Permissions::of(&[
        Permission::Read,
        Permission::Compile,
        Permission::Execute,
        Permission::WriteArtifact,
    ]);
    let workspace = open(&scratch, permissions)?;
    let said = |given: &str| {
        let request = [
            r#"{"version":1,"id":"1","verb":"debug_game","params":{"seconds":1,"#,
            r#""breakpoints":[{"path":"rules/door.fwdoc","graph":1,"node":1}],"#,
            given,
            "}}",
        ]
        .concat();
        let response = super::answer(&workspace, request.as_bytes());
        response.write(workspace.limits().response).text
    };
    for (given, wrong) in [
        (r#""input":3"#, "a list of steps"),
        (r#""input":[{"at":1,"action":"a","x":1}]"#, "at most 64"),
    ] {
        let answered = said(given);
        assert!(answered.contains(wrong), "{answered}");
    }
    // Without trust nothing runs, and that, not `scene`, is what is said.
    let answered = said(r#""scene":"res://play.tscn""#);
    assert!(!answered.contains("scene"), "{answered}");
    Ok(())
}

#[test]
fn payloads_over_the_limits_are_refused_in_both_directions() -> Outcome {
    let scratch = project()?;
    let limited =
        |limits| -> Result<Workspace, Box<dyn Error>> { Ok(reader(&scratch)?.limited(limits)) };
    let request = Limits {
        request: DESCRIBE.len() - 1,
        ..Limits::default()
    };
    let code = refused(&limited(request)?, DESCRIBE);
    assert_eq!(code.as_deref(), Some("payload_too_large"));
    let documents = Limits {
        documents: 1,
        ..Limits::default()
    };
    let code = refused(&limited(documents)?, DESCRIBE);
    assert_eq!(code.as_deref(), Some("payload_too_large"));
    let response = super::answer(&reader(&scratch)?, DESCRIBE.as_bytes()).write(200);
    assert!(!response.done);
    assert!(response.text.contains(r#""code":"payload_too_large""#));
    assert!(response.text.contains(r#""id":"7""#));
    let small = Limits {
        document: 4,
        ..Limits::default()
    };
    let why = read_document(&limited(small)?, "rules/door.fwdoc").err();
    assert_eq!(why.map(|why| why.code), Some(Code::PayloadTooLarge));
    Ok(())
}

#[test]
fn paths_stay_inside_the_project_and_edits_stay_out_of_what_is_not_the_users() -> Outcome {
    let scratch = project()?;
    let outside = Scratch::new()?;
    fs::write(outside.file("held.fwdoc"), "")?;
    fs::create_dir_all(scratch.file("addons").join("kit"))?;
    let workspace = reader(&scratch)?;
    let code = |path: &str| workspace.locate(path).err().map(|why| why.code);
    for path in [
        "",
        "..",
        "../held.fwdoc",
        "rules/../../held.fwdoc",
        "./Game.fwks",
        "/held.fwdoc",
        r"\held.fwdoc",
        "C:held.fwdoc",
        r"C:\held.fwdoc",
        r"\\server\share",
        "rules/door.fwdoc:stream",
        "NUL",
        "rules./door.fwdoc",
    ] {
        assert_eq!(code(path), Some(Code::OutsideProject), "{path:?}");
    }
    assert_eq!(code("rules/door.fwdoc"), None);
    assert_eq!(code("rules/new.fwdoc"), None);
    #[cfg(windows)]
    {
        let link = scratch.file("away");
        // `mklink` does not read the extended spelling of a folder.
        let plain = [&link, outside.path()].map(crate::storage::display);
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args(plain)
            .output()?;
        assert!(made.status.success(), "no junction was made");
        assert_eq!(code("away/held.fwdoc"), Some(Code::OutsideProject));
        fs::remove_dir(&link)?;
    }

    // Reading a project grants no edit of it.
    let why = workspace.locate_for_edit("rules/door.fwdoc").err();
    assert_eq!(why.map(|why| why.code), Some(Code::PermissionDenied));
    let editor = open(&scratch, Permissions::of(&[Permission::Edit]))?;
    assert!(editor.locate_for_edit("rules/door.fwdoc").is_ok());
    for path in [
        "addons/kit/rule.fwdoc",
        "Addons/new.fwdoc",
        "frameworks/rule.fwdoc",
        "frameworks_generated/rule.fwdoc",
        "rules/.godot/rule.fwdoc",
    ] {
        let why = editor.locate_for_edit(path).err().map(|why| why.code);
        assert_eq!(why, Some(Code::Protected), "{path}");
    }
    Ok(())
}

#[test]
fn only_a_project_folder_is_opened() -> Outcome {
    let scratch = Scratch::new()?;
    let code = |path: std::path::PathBuf| {
        let opened = Workspace::open(&path, Permissions::default());
        opened.err().map(|why| why.code)
    };
    assert_eq!(code(scratch.path().to_path_buf()), Some(Code::NotAProject));
    assert_eq!(code(scratch.file("absent")), Some(Code::NotFound));
    Ok(())
}

#[test]
fn every_refusal_has_a_code_of_its_own() {
    let all = [
        Code::Malformed,
        Code::UnsupportedVersion,
        Code::UnknownVerb,
        Code::PayloadTooLarge,
        Code::PermissionDenied,
        Code::OutsideProject,
        Code::Protected,
        Code::NotAProject,
        Code::NotFound,
        Code::Unreadable,
        Code::StaleRevision,
        Code::Untrusted,
        Code::EditRefused,
        Code::AlreadyExists,
        Code::ConfirmationRequired,
        Code::WriteFailed,
        Code::Cancelled,
        Code::BuildFailed,
    ];
    let names: std::collections::BTreeSet<_> = all.iter().map(|code| code.name()).collect();
    assert_eq!(names.len(), all.len());
}

#[test]
fn the_command_answers_on_its_output_and_ends_by_the_outcome() -> Outcome {
    let scratch = project()?;
    let run = |words: &[&str], input: &str| {
        let mut args: Vec<OsString> = words.iter().map(OsString::from).collect();
        if args.last().is_some_and(|word| word == "--project") {
            args.push(scratch.path().into());
        }
        let (mut out, mut errors) = (Vec::new(), Vec::new());
        let ended = cli::serve(args, input.as_bytes(), &mut out, &mut errors);
        let said = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
        (ended, said(out), said(errors))
    };
    let (ended, out, errors) = run(&["--project"], DESCRIBE);
    assert_eq!((ended, errors.as_str()), (cli::DONE, ""));
    assert!(out.ends_with("}\n") && out.contains(r#""outcome":"done""#));
    let (ended, out, _) = run(&["--project"], "{}");
    assert_eq!(ended, cli::REFUSED);
    assert!(out.contains(r#""code":"malformed_request""#));
    // What is over the limit is not read to its end.
    let long = " ".repeat(Limits::default().request + 1);
    let (ended, out, _) = run(&["--project"], &long);
    assert_eq!(ended, cli::REFUSED);
    assert!(out.contains("payload_too_large"));
    let (ended, out, _) = run(&["--project", "absent-folder"], DESCRIBE);
    assert_eq!(ended, cli::REFUSED);
    assert!(out.contains(r#""code":"not_found""#) && out.contains(r#""id":"7""#));
    for wrong in [&[][..], &["--allow"], &["--project", "a", "b"]] {
        let (ended, out, errors) = run(wrong, DESCRIBE);
        assert_eq!((ended, out.as_str()), (cli::MISUSED, ""));
        assert!(errors.contains("editor api --project DIR"));
    }
    Ok(())
}
