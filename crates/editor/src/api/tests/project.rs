//! The questions and changes that are about the whole project.

use super::super::access::{Permission, Permissions, Toolchain, Workspace};
use super::super::cli;
use super::query::{Door, door};
use super::{Outcome, open};
use crate::storage::tests::Scratch;
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;

type Made<T> = Result<T, Box<dyn Error>>;

const EVERY: [Permission; 3] = [Permission::Read, Permission::Edit, Permission::Delete];

/// A session with a folder of the editor of its own, outside the project.
struct Session {
    workspace: Workspace,
    state: Scratch,
}

fn session(project: &Scratch) -> Made<Session> {
    let state = Scratch::new()?;
    let toolchain = Toolchain {
        state: Some(state.path().to_path_buf()),
        ..Toolchain::default()
    };
    let workspace = open(project, Permissions::of(&EVERY))?.with(toolchain);
    Ok(Session { workspace, state })
}

impl Session {
    fn answer(&self, verb: &str, params: &str) -> Made<Json> {
        let request = [
            r#"{"version":1,"id":"p","verb":""#,
            verb,
            r#"","params":"#,
            params,
            "}",
        ]
        .concat();
        let response = super::super::answer(&self.workspace, request.as_bytes());
        let written = response.write(self.workspace.limits().response);
        Ok(parse_json(&written.text).ok_or("not JSON")?)
    }

    fn done(&self, verb: &str, params: &str) -> Made<Json> {
        let held = self.answer(verb, params)?;
        if held.get("outcome").and_then(Json::text) != Some("done") {
            return Err(held.write().ok_or("not written")?.into());
        }
        let result = held.get("receipt").and_then(|held| held.get("result"));
        Ok(result.ok_or("no result")?.clone())
    }

    /// The code of the refusal.
    fn refused(&self, verb: &str, params: &str) -> Made<String> {
        let held = self.answer(verb, params)?;
        let code = held.get("refusal").and_then(|held| held.get("code"));
        let code = code.and_then(Json::text);
        Ok(code.ok_or("not refused")?.into())
    }

    /// The revision of the document at `path`, as a request writes it.
    fn revision(&self, path: &str) -> Made<String> {
        let held = self.done("describe_project", "{}")?;
        let documents = held.get("documents").ok_or("no documents")?;
        let mut all = documents.list().iter();
        let found = all.find(|held| held.get("path").and_then(Json::text) == Some(path));
        let revision = found.and_then(|held| held.get("revision"));
        Ok(revision.and_then(Json::write).ok_or("no revision")?)
    }
}

fn list<'a>(held: &'a Json, name: &str) -> &'a [Json] {
    held.get(name).map_or(&[], Json::list)
}

fn texts<'a>(held: &'a [Json], name: &str) -> Vec<&'a str> {
    held.iter()
        .filter_map(|held| held.get(name).and_then(Json::text))
        .collect()
}

fn flag(held: &Json, name: &str) -> Option<bool> {
    match held.get(name) {
        Some(Json::Bool(held)) => Some(*held),
        _ => None,
    }
}

/// The request params of one target of `door.fwdoc`.
fn target(rest: &str) -> String {
    [r#"{"path":"door.fwdoc""#, rest, "}"].concat()
}

#[test]
fn search_and_impact_follow_what_the_documents_hold() -> Outcome {
    let Door { scratch, .. } = door()?;
    let session = session(&scratch)?;
    let found = session.done("search_project", r#"{"text":"main","kind":"graph"}"#)?;
    let paths = texts(list(&found, "items"), "path");
    assert_eq!(paths, ["door.fwdoc", "hall.fwdoc"]);
    assert_eq!(texts(list(&found, "unread"), "path"), ["torn.fwdoc"]);

    // The variable is the second declaration of the document.
    let symbols = session.done("list_symbols", r#"{"path":"door.fwdoc"}"#)?;
    let number = |sort: &str| {
        let mut all = list(&symbols, "items").iter();
        let found = all.find(|held| held.get("sort").and_then(Json::text) == Some(sort));
        found.and_then(|held| held.get("symbol")?.whole())
    };
    let count = number("variable").ok_or("no variable")?.to_string();
    let class = number("class").ok_or("no class")?.to_string();
    let count = target(&[r#","symbol":"#, &count].concat());
    let class = target(&[r#","symbol":"#, &class].concat());

    let impact = session.done("trace_impact", &[r#"{"target":"#, &count, "}"].concat())?;
    let hits = list(&impact, "hits");
    let sorts = texts(hits, "sort");
    assert_eq!(sorts.iter().filter(|sort| **sort == "node").count(), 3);
    assert!(sorts.contains(&"graph"), "{sorts:?}");
    assert_eq!(impact.get("truncated"), Some(&Json::Null));
    let chain = hits.first().map(|hit| list(hit, "chain"));
    let kinds = texts(chain.ok_or("no hit")?, "kind");
    assert!(kinds == ["reads"] || kinds == ["writes"], "{kinds:?}");

    for (bound, why) in [(r#""depth":1"#, "depth"), (r#""limit":1"#, "count")] {
        let params = [r#"{"target":"#, &count, ",", bound, "}"].concat();
        let cut = session.done("trace_impact", &params)?;
        assert_eq!(cut.get("truncated").and_then(Json::text), Some(why));
    }

    // Another document takes the class.
    let impact = session.done("trace_impact", &[r#"{"target":"#, &class, "}"].concat())?;
    let paths = texts(list(&impact, "hits"), "path");
    assert!(paths.contains(&"hall.fwdoc"), "{paths:?}");

    let graph = target(r#","graph":0"#);
    let path = |from: &str, to: &str, rest: &str| {
        let params = [r#"{"from":"#, from, r#","to":"#, to, rest, "}"].concat();
        session.done("find_path", &params)
    };
    let found = path(&graph, &count, "")?;
    assert_eq!(flag(&found, "found"), Some(true));
    assert_eq!(list(&found, "path").len(), 2);
    assert_eq!(
        texts(list(&found, "path"), "kind").first(),
        Some(&"contains")
    );
    let short = path(&graph, &count, r#","hops":1"#)?;
    assert_eq!(flag(&short, "found"), Some(false));
    assert_eq!(flag(&short, "exhausted"), Some(true));
    let none = path(&count, &graph, "")?;
    assert_eq!(flag(&none, "found"), Some(false));
    assert_eq!(flag(&none, "exhausted"), Some(false));
    Ok(())
}

/// The params that add a graph to each of two documents.
fn both(first: &str, second: &str, rest: &str) -> String {
    let one = |path: &str, revision: &str| {
        [
            r#"{"path":""#,
            path,
            r#"","revision":"#,
            revision,
            r#","edits":[{"op":"create_graph","name":"More"}]}"#,
        ]
        .concat()
    };
    let (first, second) = (one("a.fwdoc", first), one("b.fwdoc", second));
    [r#"{"documents":["#, &first, ",", &second, "]", rest, "}"].concat()
}

/// A project of two empty documents and the session on it.
fn pair() -> Made<(Scratch, Session)> {
    let scratch = Scratch::new()?;
    fs::write(scratch.file("project.godot"), "config_version=5\n")?;
    let session = session(&scratch)?;
    session.done("create_document", r#"{"path":"a.fwdoc"}"#)?;
    session.done("create_document", r#"{"path":"b.fwdoc"}"#)?;
    Ok((scratch, session))
}

#[test]
fn several_documents_are_saved_as_one_or_not_at_all() -> Outcome {
    let (scratch, session) = pair()?;
    let (a, b) = (session.revision("a.fwdoc")?, session.revision("b.fwdoc")?);
    let before = fs::read(scratch.file("a.fwdoc"))?;
    let stale = both(&a, &a, "");
    let stale = stale.replace(r#""length":"#, r#""length":1"#);
    assert_eq!(session.refused("edit_documents", &stale)?, "stale_revision");
    assert_eq!(fs::read(scratch.file("a.fwdoc"))?, before);

    let dry = session.done("edit_documents", &both(&a, &b, r#","dry_run":true"#))?;
    assert_eq!(flag(&dry, "written"), Some(false));
    assert_eq!(fs::read(scratch.file("a.fwdoc"))?, before);

    let done = session.done("edit_documents", &both(&a, &b, ""))?;
    assert_eq!(list(&done, "documents").len(), 2);
    assert_ne!(session.revision("a.fwdoc")?, a);
    assert_ne!(session.revision("b.fwdoc")?, b);
    Ok(())
}

#[test]
fn a_save_that_was_cut_off_is_finished_by_recover() -> Outcome {
    let (scratch, session) = pair()?;
    let (a, b) = (session.revision("a.fwdoc")?, session.revision("b.fwdoc")?);
    // Its replacement is refused, so the save stops after the first document.
    let held = crate::storage::refusing(&scratch.file("b.fwdoc"));
    let params = both(&a, &b, "");
    let why = session.refused("edit_documents", &params)?;
    assert_eq!(why, "recovery_required");
    drop(held);
    assert_eq!(session.revision("b.fwdoc")?, b);
    assert!(session.state.file("journals").is_dir());

    let waiting = session.done("recover", r#"{"dry_run":true}"#)?;
    assert_eq!(texts(list(&waiting, "saves"), "outcome"), ["waiting"]);
    assert_eq!(session.refused("recover", "{}")?, "confirmation_required");
    let done = session.done("recover", r#"{"confirm":true}"#)?;
    assert_eq!(texts(list(&done, "saves"), "outcome"), ["completed"]);
    assert_ne!(session.revision("b.fwdoc")?, b);
    let clean = session.done("recover", "{}")?;
    assert!(list(&clean, "saves").is_empty());
    Ok(())
}

#[test]
fn a_document_another_needs_stays_and_a_moved_one_keeps_the_project() -> Outcome {
    let Door { scratch, .. } = door()?;
    fs::write(
        scratch.file("Game.fwks"),
        "frameworks-project 1\nentry door.fwdoc\n",
    )?;
    let session = session(&scratch)?;
    let revision = session.revision("door.fwdoc")?;
    let stated = |path: &str, revision: &str, rest: &str| {
        [
            r#"{"path":""#,
            path,
            r#"","revision":"#,
            revision,
            rest,
            "}",
        ]
        .concat()
    };
    let delete = stated("door.fwdoc", &revision, r#","confirm":true"#);
    // A document that cannot be read may be one that needs it.
    assert_eq!(session.refused("delete_document", &delete)?, "unreadable");
    fs::remove_file(scratch.file("torn.fwdoc"))?;
    assert_eq!(session.refused("delete_document", &delete)?, "in_use");
    assert!(scratch.file("door.fwdoc").is_file());

    let to = r#","to":"rules.fwdoc""#;
    let dry = stated(
        "door.fwdoc",
        &revision,
        &[to, r#","dry_run":true"#].concat(),
    );
    session.done("move_document", &dry)?;
    assert!(scratch.file("door.fwdoc").is_file());
    let unconfirmed = stated("door.fwdoc", &revision, to);
    let why = session.refused("move_document", &unconfirmed)?;
    assert_eq!(why, "confirmation_required");
    let moved = [to, r#","confirm":true"#].concat();
    session.done("move_document", &stated("door.fwdoc", &revision, &moved))?;
    assert!(!scratch.file("door.fwdoc").exists());
    assert!(scratch.file("rules.fwdoc").is_file());
    let manifest = fs::read_to_string(scratch.file("Game.fwks"))?;
    assert_eq!(manifest, "frameworks-project 1\nentry rules.fwdoc\n");

    let hall = session.revision("hall.fwdoc")?;
    let delete = stated("hall.fwdoc", &hall, r#","confirm":true"#);
    let done = session.done("delete_document", &delete)?;
    assert!(!scratch.file("hall.fwdoc").exists());
    let kept = done.get("kept").and_then(Json::text).ok_or("no copy")?;
    assert!(std::path::Path::new(kept).is_file());
    Ok(())
}

#[test]
fn a_read_only_document_is_neither_deleted_nor_moved() -> Outcome {
    let (scratch, session) = pair()?;
    let revision = session.revision("a.fwdoc")?;
    let file = scratch.file("a.fwdoc");
    let mut permissions = fs::metadata(&file)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions.clone())?;
    let stated = [r#"{"path":"a.fwdoc","revision":"#, &revision].concat();
    let delete = [stated.as_str(), r#","confirm":true}"#].concat();
    let moved = [stated.as_str(), r#","to":"c.fwdoc","confirm":true}"#].concat();
    let deleted = session.refused("delete_document", &delete);
    let relocated = session.refused("move_document", &moved);
    let (stayed, copied) = (file.is_file(), scratch.file("c.fwdoc").exists());
    // Writable again, or the folder of the test cannot be removed.
    if stayed {
        #[expect(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&file, permissions)?;
    }
    assert_eq!(deleted?, "write_failed");
    assert_eq!(relocated?, "write_failed");
    assert!(stayed && !copied);
    Ok(())
}

#[test]
fn a_moved_document_keeps_its_permissions() -> Outcome {
    let (scratch, session) = pair()?;
    let revision = session.revision("a.fwdoc")?;
    let private = fs::Permissions::from_mode(0o600);
    fs::set_permissions(scratch.file("a.fwdoc"), private)?;
    let stated = [r#"{"path":"a.fwdoc","revision":"#, &revision].concat();
    let moved = [stated.as_str(), r#","to":"c.fwdoc","confirm":true}"#].concat();
    session.done("move_document", &moved)?;
    let kept = fs::metadata(scratch.file("c.fwdoc"))?.permissions().mode();
    assert_eq!(kept & 0o777, 0o600);
    Ok(())
}

#[test]
fn every_permission_at_once_is_not_trust() -> Outcome {
    let words = ["--project", "x", "--allow-all"];
    let asked = cli::asked(words.iter().map(Into::into).collect()).ok_or("refused")?;
    for permission in [
        Permission::Edit,
        Permission::Compile,
        Permission::Execute,
        Permission::WriteArtifact,
        Permission::Export,
        Permission::Delete,
    ] {
        assert!(asked.given.contains(&permission), "{permission:?}");
    }
    assert!(!asked.toolchain().trust);
    Ok(())
}

#[test]
fn a_set_over_a_read_only_document_writes_none() -> Outcome {
    let (scratch, session) = pair()?;
    let (a, b) = (session.revision("a.fwdoc")?, session.revision("b.fwdoc")?);
    let before = fs::read(scratch.file("a.fwdoc"))?;
    // A rename asks no right of the file it replaces.
    let file = scratch.file("b.fwdoc");
    let writable = fs::metadata(&file)?.permissions();
    let mut permissions = writable.clone();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions)?;
    let why = session.refused("edit_documents", &both(&a, &b, ""));
    fs::set_permissions(&file, writable)?;
    assert_eq!(why?, "write_failed");
    assert_eq!(fs::read(scratch.file("a.fwdoc"))?, before);
    assert_eq!(session.revision("b.fwdoc")?, b);
    Ok(())
}

#[test]
fn a_path_that_differs_in_case_is_another_document() -> Outcome {
    let (scratch, session) = pair()?;
    session.done("create_document", r#"{"path":"A.fwdoc"}"#)?;
    let entry = "frameworks-project 1\nentry A.fwdoc\n";
    fs::write(scratch.file("Game.fwks"), entry)?;
    let revision = session.revision("a.fwdoc")?;
    let delete = [
        r#"{"path":"a.fwdoc","confirm":true,"revision":"#,
        &revision,
        "}",
    ]
    .concat();
    session.done("delete_document", &delete)?;
    assert!(!scratch.file("a.fwdoc").exists() && scratch.file("A.fwdoc").is_file());
    assert_eq!(fs::read_to_string(scratch.file("Game.fwks"))?, entry);
    Ok(())
}
