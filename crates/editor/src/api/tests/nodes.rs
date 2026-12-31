//! What can be added to a graph, what is said of nodes that cannot compile
//! and what an undo reports as taken away.

use super::{Outcome, open};
use crate::api::access::{Permission, Permissions, Workspace};
use crate::storage::tests::Scratch;
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;

mod document_edits;
mod receipts;

pub(super) struct Desk {
    pub(super) scratch: Scratch,
    workspace: Workspace,
}

/// A project of one new document whose function `open` of the class `Door`
/// is graph 1, with a member `count` (symbol 1).
pub(super) fn desk() -> Result<Desk, Box<dyn Error>> {
    let scratch = Scratch::new()?;
    fs::write(scratch.file("project.godot"), "config_version=5\n")?;
    let all = Permissions::of(&[Permission::Read, Permission::Edit]);
    let workspace = open(&scratch, all)?;
    let desk = Desk { scratch, workspace };
    desk.done("create_document", r#"{"path":"a.fwdoc"}"#)?;
    desk.edited(
        r#"{"op":"add_symbol","sort":"class","name":"Door","as":"door"},
        {"op":"add_symbol","sort":"variable","name":"count","type":"i64","owner":"@door"},
        {"op":"add_symbol","sort":"function","name":"open","owner":"@door"}"#,
    )?;
    Ok(desk)
}

impl Desk {
    /// The whole answer to `verb` with `params`.
    fn asked(&self, verb: &str, params: &str) -> Result<Json, Box<dyn Error>> {
        let request = [
            r#"{"version":1,"id":"1","verb":""#,
            verb,
            r#"","params":"#,
            params,
            "}",
        ]
        .concat();
        let response = crate::api::answer(&self.workspace, request.as_bytes());
        let written = response.write(self.workspace.limits().response);
        Ok(parse_json(&written.text).ok_or("not an answer")?)
    }

    pub(super) fn done(&self, verb: &str, params: &str) -> Result<Json, Box<dyn Error>> {
        let answer = self.asked(verb, params)?;
        let result = answer.get("receipt").and_then(|held| held.get("result"));
        match result {
            Some(result) => Ok(result.clone()),
            None => Err(answer.write().ok_or("not written")?.into()),
        }
    }

    fn revision(&self) -> Result<String, Box<dyn Error>> {
        let result = self.done("list_graphs", r#"{"path":"a.fwdoc"}"#)?;
        let document = result.get("document").ok_or("no document")?;
        let revision = document.get("revision").and_then(Json::write);
        Ok(revision.ok_or("no revision")?)
    }

    /// The parameters of an edit of the document as it is now.
    fn batch(&self, more: &str, edits: &str) -> Result<String, Box<dyn Error>> {
        let head = [r#"{"path":"a.fwdoc","revision":"#, &self.revision()?].concat();
        let edits = edits.replace('\n', " ");
        Ok([&head, more, r#","edits":["#, &edits, "]}"].concat())
    }

    pub(super) fn edited(&self, edits: &str) -> Result<Json, Box<dyn Error>> {
        self.done("edit_document", &self.batch("", edits)?)
    }

    /// Why the edits are refused.
    pub(super) fn refused_with(&self, edits: &str) -> Result<String, Box<dyn Error>> {
        let answer = self.asked("edit_document", &self.batch("", edits)?)?;
        let refusal = answer.get("refusal").ok_or("it was taken")?;
        let message = refusal.get("message").and_then(Json::text);
        Ok(message.ok_or("no message")?.to_string())
    }

    /// The refusal of adding `kind` to `graph` in a dry run, as its code and
    /// its message.
    pub(super) fn refused(
        &self,
        graph: &str,
        kind: &str,
    ) -> Result<Option<(String, String)>, Box<dyn Error>> {
        let edit = [
            r#"{"op":"add_node","graph":"#,
            graph,
            r#","kind":""#,
            kind,
            r#""}"#,
        ]
        .concat();
        let params = self.batch(r#","dry_run":true"#, &edit)?;
        let answer = self.asked("edit_document", &params)?;
        let Some(why) = answer.get("refusal") else {
            return Ok(None);
        };
        let held = |name| why.get(name).and_then(Json::text).map(str::to_owned);
        let code = held("code").ok_or("no code")?;
        Ok(Some((code, held("message").ok_or("no message")?)))
    }

    /// The words of everything that can be added to `graph`.
    fn kinds(&self, graph: &str) -> Result<Vec<String>, Box<dyn Error>> {
        let params = [r#"{"path":"a.fwdoc","graph":"#, graph, "}"].concat();
        let result = self.done("list_node_kinds", &params)?;
        let items = result.get("items").ok_or("no items")?.list();
        let words = items.iter().map(|item| {
            let word = item.get("kind").and_then(Json::text);
            word.map(str::to_owned).ok_or("no word")
        });
        Ok(words.collect::<Result<_, _>>()?)
    }
}

/// The codes and nodes of the findings under `name`.
fn found(held: &Json, name: &str) -> Vec<(String, Option<i64>)> {
    let list = held.get(name).map_or(&[][..], Json::list);
    let found = list.iter().filter_map(|item| {
        let code = item.get("code").and_then(Json::text)?;
        Some((code.to_owned(), item.get("node").and_then(Json::whole)))
    });
    found.collect()
}

#[test]
fn a_node_the_palette_cannot_add_is_refused_with_the_reason() -> Outcome {
    let desk = desk()?;
    for kind in [
        "damage",
        "health",
        "set-health",
        "death",
        "compare",
        "constant",
        "boolean",
        "function",
        "macro",
        "entry=2",
    ] {
        let (code, message) = desk.refused("1", kind)?.ok_or(kind)?;
        assert_eq!(code, "edit_refused", "{kind}");
        assert!(message.contains(kind), "{message}");
    }
    let (_, message) = desk.refused("1", "compare")?.ok_or("admitted")?;
    assert!(message.contains("relate:less:f64"), "{message}");
    // What the editor makes with a pin or a wire stays.
    for kind in ["reroute-exec", "sequence:3", "literal:list:f64", "add-i64"] {
        assert_eq!(desk.refused("1", kind)?, None, "{kind}");
    }
    Ok(())
}

#[test]
fn what_is_listed_for_a_graph_is_what_it_admits() -> Outcome {
    let desk = desk()?;
    let kinds = desk.kinds("1")?;
    for one in ["add-i64", "branch", "get=1", "set=1", "for", "return=2"] {
        assert!(kinds.iter().any(|kind| kind == one), "{one}: {kinds:?}");
    }
    for one in ["compare", "damage", "constant", "entry=2"] {
        assert!(kinds.iter().all(|kind| kind != one), "{one}");
    }
    let mut unique = kinds.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), kinds.len());
    for kind in &kinds {
        assert_eq!(desk.refused("1", kind)?, None, "{kind}");
    }
    Ok(())
}

#[test]
fn the_list_of_kinds_is_paged_and_about_one_graph() -> Outcome {
    let desk = desk()?;
    let all = desk.kinds("1")?;
    let params = r#"{"path":"a.fwdoc","graph":1,"offset":1,"limit":2}"#;
    let page = desk.done("list_node_kinds", params)?;
    let total = page.get("total").and_then(Json::whole);
    assert_eq!(total, i64::try_from(all.len()).ok());
    assert_eq!(page.get("next").and_then(Json::whole), Some(3));
    let items = page.get("items").ok_or("no items")?.list();
    let words: Vec<_> = items
        .iter()
        .filter_map(|item| item.get("kind").and_then(Json::text))
        .collect();
    let second = all.iter().skip(1).take(2);
    assert_eq!(words, second.map(String::as_str).collect::<Vec<_>>());
    let first = items.first().ok_or("empty")?;
    assert!(first.get("title").and_then(Json::text).is_some());
    assert!(first.get("category").and_then(Json::text).is_some());
    let answer = desk.asked("list_node_kinds", r#"{"path":"a.fwdoc","graph":9}"#)?;
    let code = answer.get("refusal").and_then(|held| held.get("code"));
    assert_eq!(code.and_then(Json::text), Some("not_found"));
    Ok(())
}

#[test]
fn a_node_outside_a_function_is_reported_as_the_compiler_refuses_it() -> Outcome {
    let desk = desk()?;
    let receipt = desk.edited(r#"{"op":"add_node","graph":0,"kind":"literal-i64"}"#)?;
    let expected = Vec::from([(String::from("FC0014"), Some(0))]);
    assert_eq!(found(&receipt, "diagnostics"), expected);
    let params = r#"{"path":"a.fwdoc"}"#;
    let read = desk.done("read_diagnostics", params)?;
    assert_eq!(found(&read, "items"), expected);
    let validated = desk.done("validate", params)?;
    assert_eq!(found(&validated, "diagnostics"), expected);
    assert_eq!(found(&validated, "refusals"), expected);
    Ok(())
}

/// What a receipt says was taken away, leaving out what is zero.
fn removed(receipt: &Json) -> Result<Vec<(String, i64)>, Box<dyn Error>> {
    let Some(Json::Object(members)) = receipt.get("removes") else {
        return Err("no removes".into());
    };
    let amounts = members.iter().filter_map(|(name, held)| {
        let amount = held.whole().filter(|amount| *amount != 0)?;
        Some((name.clone(), amount))
    });
    Ok(amounts.collect())
}

/// Send the request a receipt gave to take it back.
fn undone(desk: &Desk, receipt: &Json) -> Result<Json, Box<dyn Error>> {
    let params = receipt.get("undo").and_then(|held| held.get("params"));
    let params = params.and_then(Json::write).ok_or("no undo")?;
    desk.done("edit_document", &params)
}

#[test]
fn an_undo_reports_only_what_it_takes_away() -> Outcome {
    let desk = desk()?;
    desk.edited(
        r#"{"op":"add_node","graph":1,"kind":"get=1","as":"read"},
        {"op":"add_node","graph":1,"kind":"set=1","as":"write"},
        {"op":"connect","graph":1,"from":{"node":"@read","pin":"value"},"to":{"node":"@write","pin":"value"}}"#,
    )?;
    let edit = r#"{"op":"remove_symbol","symbol":1}"#;
    let params = desk.batch(r#","confirm":true"#, edit)?;
    let receipt = desk.done("edit_document", &params)?;
    let restored = undone(&desk, &receipt)?;
    assert_eq!(removed(&restored)?, Vec::new());
    // Taking the restore back takes the two nodes and their wire again.
    let again = undone(&desk, &restored)?;
    let lost = [("nodes", 2), ("links", 1)];
    let lost = lost.map(|(name, amount)| (String::from(name), amount));
    assert_eq!(removed(&again)?, Vec::from(lost));
    // A graph that an undo takes away is counted with its nodes.
    let made = desk.edited(
        r#"{"op":"create_graph","name":"Spare","as":"spare"},
        {"op":"add_node","graph":"@spare","kind":"literal-i64"}"#,
    )?;
    let back = undone(&desk, &made)?;
    let lost = [("graphs", 1), ("body_nodes", 1)];
    let lost = lost.map(|(name, amount)| (String::from(name), amount));
    assert_eq!(removed(&back)?, Vec::from(lost));
    Ok(())
}

#[test]
fn a_class_is_marked_as_the_graph_of_an_ability_and_back() -> Outcome {
    let desk = desk()?;
    let written = || fs::read_to_string(desk.scratch.file("a.fwdoc"));
    let before = written()?;
    let edits = r#"{"op":"add_symbol","sort":"class","name":"Strike","as":"strike"},
        {"op":"set_symbol","symbol":"@strike","ability":true}"#;
    desk.done("edit_document", &desk.batch(r#","upgrade":true"#, edits)?)?;
    let marked = written()?;
    assert_ne!(before, marked);
    let held = visual::document::decode(&marked).map_err(|error| error.problem.message())?;
    let classes = &held.symbols.classes;
    let strike = classes.iter().find(|class| &*class.name == "Strike");
    assert!(strike.is_some_and(|class| class.ability), "{marked}");
    Ok(())
}

#[test]
fn a_name_that_is_refused_says_what_it_would_repeat() -> Outcome {
    let desk = desk()?;
    desk.edited(r#"{"op":"set_signature","symbol":2,"outputs":[{"name":"hit","type":"bool"}]}"#)?;
    let edit = r#"{"op":"add_symbol","sort":"signal","name":"hit","owner":0}"#;
    let message = desk.refused_with(edit)?;
    assert!(
        message.contains(r#"(signal "hit" and result "hit" of Door.open)"#),
        "{message}"
    );
    Ok(())
}

#[test]
fn a_function_of_a_base_class_of_the_same_document_is_overridden() -> Outcome {
    let desk = desk()?;
    desk.edited(
        r#"{"op":"add_symbol","sort":"class","name":"Base","as":"base"},
        {"op":"add_symbol","sort":"function","name":"swing","owner":"@base"},
        {"op":"add_symbol","sort":"class","name":"Gate","as":"gate"},
        {"op":"set_symbol","symbol":"@gate","base":"@base"}"#,
    )?;
    let receipt = desk.edited(
        r#"{"op":"add_symbol","sort":"class","name":"Wing","as":"wing"},
        {"op":"add_symbol","sort":"function","name":"turn","owner":"@wing","as":"turn"},
        {"op":"add_symbol","sort":"class","name":"Flap","as":"flap"},
        {"op":"set_symbol","symbol":"@flap","base":"@wing"},
        {"op":"add_symbol","sort":"function","owner":"@flap","overrides":"@turn"}"#,
    )?;
    let written = receipt.write().ok_or("not written")?;
    assert!(found(&receipt, "diagnostics").is_empty(), "{written}");
    let graphs = desk.done("list_graphs", r#"{"path":"a.fwdoc"}"#)?;
    let graphs = graphs.write().ok_or("not written")?;
    assert!(graphs.contains("Flap.turn"), "{graphs}");
    // A second declaration under that name is still taken, unless it overrides.
    let said = desk.refused_with(
        r#"{"op":"add_symbol","sort":"class","name":"Hatch","as":"hatch"},
        {"op":"add_symbol","sort":"class","name":"Lid","as":"lid"},
        {"op":"add_symbol","sort":"function","name":"shut","owner":"@lid"},
        {"op":"set_symbol","symbol":"@hatch","base":"@lid"},
        {"op":"add_symbol","sort":"function","name":"shut","owner":"@hatch"}"#,
    )?;
    assert!(said.contains("already declared"), "{said}");
    let validated = desk.done("validate", r#"{"path":"a.fwdoc"}"#)?;
    assert_eq!(validated.get("compiles"), Some(&Json::Bool(true)));
    Ok(())
}
