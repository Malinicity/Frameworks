//! Receipts that leave out what takes an edit back, for a caller who pays for
//! every byte of the answer.

use super::{Desk, desk};
use crate::api::access::Toolchain;
use crate::api::tests::{Outcome, Scratch};
use builder::Json;
use std::error::Error;

fn class(name: &str) -> String {
    [
        r#"{"op":"add_symbol","sort":"class","name":""#,
        name,
        r#""}"#,
    ]
    .concat()
}

/// One document of a set, at the revision it is at.
fn one(desk: &Desk, path: &str, edit: &str) -> Result<String, Box<dyn Error>> {
    let named = [r#"{"path":""#, path, r#"""#].concat();
    let result = desk.done("list_graphs", &[&named, "}"].concat())?;
    let document = result.get("document").ok_or("no document")?;
    let revision = document.get("revision").and_then(Json::write);
    let revision = revision.ok_or("no revision")?;
    Ok([
        &named,
        r#","revision":"#,
        &revision,
        r#","edits":["#,
        edit,
        "]}",
    ]
    .concat())
}

/// Edit both documents as one set, with `more` said of the request.
fn both(desk: &Desk, more: &str, names: [&str; 2]) -> Result<Json, Box<dyn Error>> {
    let [first, second] = names.map(class);
    let first = one(desk, "a.fwdoc", &first)?;
    let second = one(desk, "b.fwdoc", &second)?;
    let params = [r#"{"documents":["#, &first, ",", &second, "]", more, "}"];
    desk.done("edit_documents", &params.concat())
}

/// How many of the receipts of a set carry an undo of their own.
fn own(result: &Json) -> Result<usize, Box<dyn Error>> {
    let documents = result.get("documents").ok_or("no documents")?.list();
    let held = documents.iter().filter(|one| one.get("undo").is_some());
    Ok(held.count())
}

#[test]
fn an_edit_leaves_out_its_undo_when_asked_to() -> Outcome {
    let desk = desk()?;
    let short = desk.batch(r#","undo":false"#, &class("Gate"))?;
    let short = desk.done("edit_document", &short)?;
    assert_eq!(short.get("undo"), None);
    assert_eq!(short.get("written"), Some(&Json::Bool(true)));
    let full = desk.batch(r#","undo":true"#, &class("Wall"))?;
    assert!(desk.done("edit_document", &full)?.get("undo").is_some());
    Ok(())
}

#[test]
fn a_set_leaves_out_its_undo_when_asked_to_and_never_says_it_twice() -> Outcome {
    let mut desk = desk()?;
    // A set is written by the editor's journal, which needs its folder.
    let state = Scratch::new()?;
    desk.workspace = desk.workspace.with(Toolchain {
        state: Some(state.path().to_path_buf()),
        ..Toolchain::default()
    });
    desk.done("create_document", r#"{"path":"b.fwdoc"}"#)?;
    let short = both(&desk, r#","undo":false"#, ["Gate", "Wall"])?;
    assert_eq!((short.get("undo"), own(&short)?), (None, 0));
    let full = both(&desk, "", ["Roof", "Floor"])?;
    assert!(full.get("undo").is_some());
    assert_eq!(own(&full)?, 0);
    Ok(())
}
