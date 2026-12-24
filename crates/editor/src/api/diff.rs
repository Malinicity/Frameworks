//! Two versions of one document, compared as the editor's Diff does it: one
//! change at a time, with what each side says of it. Nothing is changed.

use super::access::Workspace;
use super::compile::Compiled;
use super::contract::{Code, Refusal, Verb, object, text};
use super::edit::difference;
use super::params::Params;
use super::project::read_document;
use super::query::count;
use crate::studio::Diff;
use builder::Json;
use visual::document::{Edited, differences};

/// Compare `against`, the older version, with the document at `path`.
pub(super) fn diff(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let path = params.text("path")?;
    let against = params.text("against")?;
    let expected = params.revision()?;
    let window = params.window(workspace.limits().items)?;
    params.end()?;
    let (after, now) = read_document(workspace, &path)?;
    if let Some(expected) = expected {
        after.expect(expected)?;
    }
    let (before, was) = read_document(workspace, &against)?;
    if before.id != after.id {
        let why = "`against` holds a different document, not another version of this one";
        return Err(Refusal::new(Code::Malformed, why));
    }
    let found = differences(&was, &now);
    let mut held = Diff::new(String::new(), *was, *now)
        .map_err(|error| Refusal::new(Code::Unreadable, error.message()))?;
    let total = held.changes.len();
    let end = window.offset.saturating_add(window.limit).min(total);
    let mut changes = Vec::new();
    for index in window.offset..end {
        held.choose(index);
        let Some(change) = held.changes.get(index) else {
            break;
        };
        let Some(same) = found.iter().find(|one| one.subject == change.subject) else {
            continue;
        };
        let [older, newer] = &held.sides;
        let side = if same.edited == Edited::Removed {
            older
        } else {
            newer
        };
        let Json::Object(mut members) = difference(same, side.authoring.symbols()) else {
            continue;
        };
        let said = |held: &Option<String>| held.as_deref().map_or(Json::Null, text);
        let facts = held.facts.iter().filter(|fact| fact.differs());
        let facts = facts.map(|fact| {
            object([
                ("name", text(&fact.name)),
                ("before", said(&fact.before)),
                ("after", said(&fact.after)),
            ])
        });
        members.push((String::from("label"), text(&change.label)));
        members.push((String::from("looks_only"), Json::Bool(change.looks)));
        members.push((String::from("facts"), Json::List(facts.collect())));
        changes.push(Json::Object(members));
    }
    let next = if end < total { count(end) } else { Json::Null };
    let result = Vec::from([
        ("document", after.json()),
        ("against", before.json()),
        ("total", count(total)),
        ("offset", count(window.offset)),
        ("next", next),
        ("changes", Json::List(changes)),
    ]);
    Ok(Compiled::of(Verb::Diff, false, result))
}
