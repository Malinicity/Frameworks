//! That what a schema says a tool takes is what the interface takes.

use super::edits::EDITS;
use super::schema::{Kind, Param};
use super::tools::params;
use crate::api::{self, Permissions, Verb, Workspace, object, text};
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use std::path::PathBuf;

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

/// A value of the kind, as a client that follows the schema would write it.
fn sample(kind: Kind) -> Option<Json> {
    let written = match kind {
        Kind::Text => r#""a.fwdoc""#,
        Kind::TextOrNull => "null",
        Kind::Flag => "true",
        Kind::Count | Kind::Whole | Kind::Reference => "0",
        Kind::Limit | Kind::UpTo(_) => "1",
        Kind::Revision => r#"{"length":0,"hash":"0000000000000000"}"#,
        Kind::End => r#"{"node":0,"pin":"next"}"#,
        Kind::OneOf(names) => return names.first().map(|name| text(name)),
        Kind::Edits => r#"[{"op":"create_graph","name":"x"}]"#,
        Kind::ReferenceOrNull => "null",
        Kind::References => "[0]",
        Kind::Lines => r#"["a"]"#,
        Kind::ExportOrNull => "null",
        Kind::Ports => r#"[{"name":"a"}]"#,
        Kind::Texts => r#"{"a":"b"}"#,
        Kind::Target => r#"{"path":"a.fwdoc"}"#,
        Kind::Breakpoints => r#"[{"path":"a.fwdoc","graph":0,"node":0}]"#,
        Kind::Steps => r#"["over"]"#,
        Kind::Actions => r#"[{"name":"a"}]"#,
        Kind::Capacities => r#"{"entities":512}"#,
        Kind::LayerNames => r#"{"3d_physics":{"1":"a"}}"#,
        Kind::Settings => r#"{"window/size/resizable":null}"#,
        Kind::Options => r#"{"a":true}"#,
        Kind::Events => r#"[{"type":"key","key":"A"}]"#,
        Kind::Inputs => r#"[{"at":0,"action":"a"}]"#,
        Kind::Times => "[500]",
        Kind::Decimal => "0.5",
        Kind::Vector(2) => "[0,0]",
        Kind::Vector(_) => "[0,0,0]",
        Kind::SceneValue => r#"{"type":"bool","value":true}"#,
        Kind::Route => r#"{"from":"A","to":[0,0,0]}"#,
        Kind::Cells => "[[0,0,-1,0,0]]",
        Kind::Bones => r#"[{"bone":"Hips","radius":0.1,"mass":5}]"#,
        Kind::Any => "true",
        Kind::SceneEdits => r#"[{"op":"remove_node","node":"A"}]"#,
        Kind::Follows => {
            r#"[{"path":"b.fwdoc","revision":{"length":0,"hash":"0000000000000000"}}]"#
        }
        Kind::Documents => {
            r#"[{"path":"a.fwdoc","revision":{"length":0,"hash":"0000000000000000"},"edits":[{"op":"create_graph","name":"x"}]}]"#
        }
    };
    parse_json(written)
}

/// A sample that gets as far as it can: some texts are words of a document.
fn plausible(param: Param) -> Option<Json> {
    let written = match (param.name, param.kind) {
        ("kind", _) => "literal-i64",
        ("type", Kind::Text) => "i64",
        ("value", Kind::Text) => "i64 1",
        ("pin", _) => "value",
        (_, Kind::End) => return parse_json(r#"{"node":0,"pin":"value"}"#),
        _ => return sample(param.kind),
    };
    Some(text(written))
}

/// The whole answer to `verb` with `params`.
fn asked(workspace: &Workspace, verb: &str, params: &str) -> Result<Json, Box<dyn Error>> {
    let request = [
        r#"{"version":1,"id":"1","verb":""#,
        verb,
        r#"","params":"#,
        params,
        "}",
    ]
    .concat();
    let response = api::answer(workspace, request.as_bytes());
    let written = response.write(workspace.limits().response);
    Ok(parse_json(&written.text).ok_or("not an answer")?)
}

/// The refusal of one edit that is only tried, as its code and its message.
fn tried(
    workspace: &Workspace,
    revision: &str,
    op: &str,
    given: &[Param],
) -> Result<Option<(String, String)>, Box<dyn Error>> {
    let mut members = Vec::from([(String::from("op"), text(op))]);
    for param in given {
        let value = plausible(*param).ok_or("no sample")?;
        members.push((param.name.to_owned(), value));
    }
    let edit = Json::Object(members).write().ok_or("not written")?;
    let head = [r#"{"path":"a.fwdoc","dry_run":true,"revision":"#, revision].concat();
    let params = [&head, r#","edits":["#, &edit, "]}"].concat();
    let answer = asked(workspace, "edit_document", &params)?;
    let Some(why) = answer.get("refusal") else {
        return Ok(None);
    };
    let held = |name| why.get(name).and_then(Json::text).map(str::to_owned);
    let code = held("code").ok_or("no code")?;
    Ok(Some((code, held("message").ok_or("no message")?)))
}

#[test]
fn every_edit_of_the_schema_is_taken_and_said() -> Result<(), Box<dyn Error>> {
    let id = std::process::id().to_string();
    let root = std::env::temp_dir().join(["frameworks-mcp-edits-", &id].concat());
    let project = Project(root);
    fs::create_dir_all(&project.0)?;
    fs::write(project.0.join("project.godot"), "config_version=5\n")?;
    let all: Vec<_> = Verb::ALL
        .iter()
        .flat_map(|verb| verb.permissions())
        .copied()
        .collect();
    let workspace = Workspace::open(&project.0, Permissions::of(&all));
    let workspace = workspace.map_err(|why| why.message)?;
    let revision = |answer: &Json| {
        let held = answer.get("receipt").and_then(|held| held.get("result"));
        let held = held.and_then(|held| held.get("document"));
        held.and_then(|held| held.get("revision"))
            .and_then(Json::write)
    };
    let made = asked(&workspace, "create_document", r#"{"path":"a.fwdoc"}"#)?;
    let first = revision(&made).ok_or("not created")?;
    // Something of every sort that a sample number names.
    let edits = r#"[{"op":"add_node","graph":0,"kind":"literal-i64"},
        {"op":"add_frame","graph":0},
        {"op":"add_symbol","sort":"variable","type":"i64"}]"#;
    let head = [r#"{"path":"a.fwdoc","upgrade":true,"revision":"#, &first].concat();
    let params = [&head, r#","edits":"#, &edits.replace('\n', " "), "}"].concat();
    let built = asked(&workspace, "edit_document", &params)?;
    let second = revision(&built).ok_or("not edited")?;

    for (op, _, taken) in EDITS {
        assert!(api::USAGE.contains(op), "{op} is not in the usage");
        if let Some((_, message)) = tried(&workspace, &second, op, taken)? {
            let unknown = message.contains("does not take");
            assert!(!unknown && !message.contains("no such edit"), "{message}");
        }
        for left in taken.iter().filter(|param| param.required) {
            let given: Vec<_> = taken
                .iter()
                .filter(|param| param.name != left.name)
                .copied()
                .collect();
            let code = tried(&workspace, &second, op, &given)?.map(|held| held.0);
            let named = [op, " without ", left.name].concat();
            assert_eq!(code.as_deref(), Some("malformed_request"), "{named}");
        }
    }
    Ok(())
}

/// The code of the refusal of `verb` with `given` as its parameters.
fn refused(
    workspace: &Workspace,
    verb: Verb,
    given: &[Param],
) -> Result<Option<String>, Box<dyn Error>> {
    let mut members = Vec::new();
    for param in given {
        let value = sample(param.kind).ok_or("no sample")?;
        members.push((param.name.to_owned(), value));
    }
    let request = object([
        ("version", api::number(api::VERSION)),
        ("id", text("1")),
        ("verb", text(verb.name())),
        ("params", Json::Object(members)),
    ]);
    let request = request.write().ok_or("not written")?;
    let response = api::answer(workspace, request.as_bytes());
    Ok(response.outcome.err().map(|why| why.code.name().to_owned()))
}

#[test]
fn every_schema_says_what_its_verb_takes_and_needs() -> Result<(), Box<dyn Error>> {
    let id = std::process::id().to_string();
    let root = std::env::temp_dir().join(["frameworks-mcp-schema-", &id].concat());
    let project = Project(root);
    fs::create_dir_all(&project.0)?;
    fs::write(project.0.join("project.godot"), "config_version=5\n")?;
    let all: Vec<_> = Verb::ALL
        .iter()
        .flat_map(|verb| verb.permissions())
        .copied()
        .collect();
    let workspace = Workspace::open(&project.0, Permissions::of(&all));
    let workspace = workspace.map_err(|why| why.message)?;

    for verb in Verb::ALL {
        let taken = params(verb);
        // With everything it states, nothing is unknown or of a wrong type.
        // `headless` draws nothing, so a request never gives it with `images`.
        let without = |gone: &str| {
            let kept = taken.iter().filter(|param| param.name != gone);
            kept.copied().collect::<Vec<_>>()
        };
        for given in [without("headless"), without("images")] {
            let code = refused(&workspace, verb, &given)?;
            assert_ne!(
                code.as_deref(),
                Some("malformed_request"),
                "{}",
                verb.name()
            );
        }
        // Without one it needs, the request is not whole.
        for left in taken.iter().filter(|param| param.required) {
            let given: Vec<_> = taken
                .iter()
                .filter(|param| param.name != left.name)
                .copied()
                .collect();
            let code = refused(&workspace, verb, &given)?;
            let named = [verb.name(), " without ", left.name].concat();
            assert_eq!(code.as_deref(), Some("malformed_request"), "{named}");
        }
    }
    Ok(())
}
