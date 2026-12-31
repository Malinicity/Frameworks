//! What a receipt of an edit says: what was made, what differs, what was taken
//! away, what is wrong with the outcome and how to take it back.

use super::super::access::Workspace;
use super::super::check::judge;
use super::super::contract::{DocumentStamp, Refusal, Revision, number, object, text};
use super::super::project::Listed;
use super::super::query::{count, graph_json, opened, pin_json, restore, symbol_json};
use super::Prepared;
use super::batch::Step;
use crate::storage::Base;
use builder::Json;
use visual::authoring::{Authoring, Impact};
use visual::document::{
    Difference, DocumentData, DocumentId, Edited as Change, Subject, differences, encode,
};
use visual::semantic::Symbols;

/// Room a request that undoes needs besides the document it holds.
const ENVELOPE: usize = 4096;

pub(super) fn stamp(id: DocumentId, path: &str, base: Base) -> DocumentStamp {
    DocumentStamp {
        id,
        path: String::from(path),
        revision: Revision(base),
    }
}

pub(in crate::api) fn difference(held: &Difference, symbols: &Symbols) -> Json {
    let edited = match held.edited {
        Change::Added => "added",
        Change::Removed => "removed",
        Change::Changed => "changed",
    };
    let subject = match held.subject {
        Subject::Settings => "settings",
        Subject::Declaration(_) => "declaration",
        Subject::Graph(_) => "graph",
        Subject::Node(..) => "node",
        Subject::Layout(..) => "layout",
        Subject::Input(..) => "input",
        Subject::Output(..) => "output",
        Subject::Frame(..) => "frame",
    };
    let mut members = Vec::from([
        (String::from("edited"), text(edited)),
        (String::from("subject"), text(subject)),
    ]);
    if let Subject::Declaration(id) = held.subject {
        members.push((String::from("symbol"), symbol_json(id)));
    }
    if let Some(graph) = held.subject.graph() {
        members.push((String::from("graph"), graph_json(graph)));
    }
    match held.subject {
        Subject::Node(_, node) | Subject::Layout(_, node) => {
            members.push((String::from("node"), count(node)));
        }
        Subject::Input(_, node, pin) | Subject::Output(_, node, pin) => {
            members.push((String::from("node"), count(node)));
            members.push((String::from("pin"), pin_json(pin, symbols)));
        }
        Subject::Frame(_, frame) => members.push((String::from("frame"), count(frame))),
        Subject::Settings | Subject::Declaration(_) | Subject::Graph(_) => {}
    }
    Json::Object(members)
}

/// What differs from `before`, and what the analysis says of the outcome.
pub(super) fn outcome(
    workspace: &Workspace,
    home: &DocumentStamp,
    before: &DocumentData,
    held: &Authoring,
    pending: &[&DocumentData],
) -> Result<Vec<(String, Json)>, Refusal> {
    let after = held.snapshot().map_err(|error| {
        Refusal::new(super::super::contract::Code::EditRefused, error.message())
    })?;
    let most = workspace.limits().items;
    let changes = differences(before, &after);
    let total = count(changes.len());
    let changes = changes.iter().take(most);
    let changes = changes.map(|held_change| difference(held_change, held.symbols()));
    let (mut others, unread) = opened(workspace, home, held)?;
    for other in &mut others {
        let coming = pending.iter().find(|data| data.id == other.id());
        if let Some(coming) = coming {
            *other = restore(&home.path, coming)?;
        }
    }
    let mut found = judge(held, &others).found;
    let found_total = count(found.len());
    found.truncate(most);
    let unread = unread.iter().map(Listed::json);
    let members = [
        ("changes_total", total),
        ("changes", Json::List(changes.collect())),
        ("diagnostics_total", found_total),
        ("diagnostics", Json::List(found)),
        ("unread", Json::List(unread.collect())),
    ];
    let members = members.into_iter();
    Ok(members
        .map(|(name, value)| (String::from(name), value))
        .collect())
}

/// The identities the steps of a batch made, and what they took away.
pub(super) fn steps(made: &[Step], impact: Impact) -> [(String, Json); 2] {
    let made = made.iter().map(|step| {
        let made = step.made;
        object([
            ("edit", count(step.edit)),
            ("as", step.label.as_deref().map_or(Json::Null, text)),
            ("graph", made.graph.map_or(Json::Null, graph_json)),
            ("node", made.node.map_or(Json::Null, count)),
            ("symbol", made.symbol.map_or(Json::Null, symbol_json)),
            ("frame", made.frame.map_or(Json::Null, count)),
        ])
    });
    let amount = |held: usize| number(held as u64);
    let removes = object([
        ("nodes", amount(impact.nodes)),
        ("links", amount(impact.links)),
        ("graphs", amount(impact.graphs)),
        ("body_nodes", amount(impact.body_nodes)),
        ("locals", amount(impact.locals)),
        ("values", amount(impact.values)),
        ("members", amount(impact.members)),
        ("overrides", amount(impact.overrides)),
        ("types", amount(impact.types)),
        ("emptied_rows", amount(impact.emptied)),
    ]);
    [
        (String::from("created"), Json::List(made.collect())),
        (String::from("removes"), removes),
    ]
}

/// The edit that makes a document equal to `before` again, over the revision written.
fn restoring(
    path: &str,
    revision: Revision,
    before: &DocumentData,
) -> Option<[(&'static str, Json); 3]> {
    let held = encode(before).ok()?;
    let restore = object([("op", text("restore")), ("document", Json::Text(held))]);
    Some([
        ("path", text(path)),
        ("revision", revision.json()),
        ("edits", Json::List(Vec::from([restore]))),
    ])
}

/// The request of `verb`, `null` when it is too long to be asked.
fn request(workspace: &Workspace, verb: &str, params: Json) -> Json {
    let most = workspace.limits().request.saturating_sub(ENVELOPE);
    if params.write().is_none_or(|held| held.len() > most) {
        return Json::Null;
    }
    object([("verb", text(verb)), ("params", params)])
}

/// The request that takes an edit back: the document as it was, restored over
/// the revision that was written. `null` when it is too long to be asked.
pub(super) fn undo(
    workspace: &Workspace,
    path: &str,
    revision: Revision,
    before: &DocumentData,
) -> Json {
    let Some([path, revision, edits]) = restoring(path, revision, before) else {
        return Json::Null;
    };
    let params = object([path, revision, ("confirm", Json::Bool(true)), edits]);
    request(workspace, "edit_document", params)
}

/// The request that takes an edit back by the edits that undo its steps.
pub(super) fn undo_by(
    workspace: &Workspace,
    path: &str,
    revision: Revision,
    edits: Vec<Json>,
) -> Json {
    let params = object([
        ("path", text(path)),
        ("revision", revision.json()),
        ("confirm", Json::Bool(true)),
        ("edits", Json::List(edits)),
    ]);
    request(workspace, "edit_document", params)
}

/// The one request that takes back every document that was written together.
pub(super) fn undo_set(workspace: &Workspace, held: &[Prepared], written: &[Base]) -> Json {
    let documents = held
        .iter()
        .zip(written)
        .map(|(one, base)| restoring(&one.stamp.path, Revision(*base), &one.before).map(object));
    let Some(documents) = documents.collect::<Option<Vec<_>>>() else {
        return Json::Null;
    };
    let params = object([
        ("documents", Json::List(documents)),
        ("confirm", Json::Bool(true)),
    ]);
    request(workspace, "edit_documents", params)
}
