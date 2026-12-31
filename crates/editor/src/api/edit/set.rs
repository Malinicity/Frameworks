//! Edits of several documents as one operation: every document is read, checked
//! against its revision and edited in memory before the first is written, and
//! they are written by the editor's journal, which finishes what was cut off.

use super::super::access::Workspace;
use super::super::compile::Compiled;
use super::super::contract::{Code, Refusal, Verb, text};
use super::super::making::journals;
use super::super::params::Params;
use super::{Order, Prepared, prepare, reach, report, write};
use crate::storage::journal::{self, Change, SetResult};
use crate::storage::{Base, Disk};
use builder::Json;
use visual::document::DocumentData;

fn orders(params: &mut Params, most: usize) -> Result<Vec<Order>, Refusal> {
    let documents = params.list("documents")?;
    if documents.is_empty() {
        return Err(Refusal::new(Code::Malformed, "There are no documents"));
    }
    if documents.len() > most {
        let why = "There are more documents than one set takes";
        return Err(Refusal::new(Code::PayloadTooLarge, why));
    }
    let read = documents.into_iter().map(|held| {
        let mut held = Params::within("documents", held)?;
        let order = Order::read(&mut held)?;
        held.end()?;
        Ok(order)
    });
    read.collect()
}

/// Every document in memory, edited, each only once.
fn all(
    workspace: &Workspace,
    orders: Vec<Order>,
    confirmed: bool,
) -> Result<Vec<Prepared>, Refusal> {
    let mut held: Vec<Prepared> = Vec::new();
    for order in orders {
        let named = order.relative.clone();
        let one = prepare(workspace, order, confirmed).map_err(|why| {
            let message = [&named, ": ", &why.message].concat();
            Refusal::new(why.code, message)
        })?;
        if held.iter().any(|other| other.path == one.path) {
            let message = [&named, " is given twice"].concat();
            return Err(Refusal::new(Code::Malformed, message));
        }
        held.push(one);
    }
    Ok(held)
}

/// Write every document or none, and say the revisions they hold.
pub(super) fn save(
    workspace: &Workspace,
    held: &[Prepared],
    upgrade: bool,
) -> Result<Vec<Base>, Refusal> {
    for one in held {
        write::admit_format(&one.path, &one.stamp, one.after.schema(), upgrade)?;
    }
    let changes: Vec<Change> = held
        .iter()
        .map(|one| Change {
            path: one.path.clone(),
            bytes: one.bytes.clone().into_bytes(),
            expect: one.stamp.revision.0,
        })
        .collect();
    let journals = journals(workspace)?;
    let named = |path: &std::path::Path| {
        let found = held.iter().find(|one| one.path == path);
        found.map_or("A document", |one| one.stamp.path.as_str())
    };
    match journal::publish(&Disk, &journals, &changes) {
        SetResult::Committed(bases) => Ok(bases),
        SetResult::Refused { path, error } => Err(write::failed(named(&path), error)),
        SetResult::Incomplete {
            published,
            path,
            error,
        } => {
            let message = [
                &published.len().to_string(),
                " documents were written and ",
                named(&path),
                " was not: ",
                &error.said(),
                ". recover finishes the save",
            ]
            .concat();
            Err(Refusal::new(Code::RecoveryRequired, message))
        }
    }
}

/// `edit_documents`.
pub(in crate::api) fn edit_set(
    workspace: &Workspace,
    mut params: Params,
) -> Result<Compiled, Refusal> {
    let orders = orders(&mut params, workspace.limits().items)?;
    let dry_run = params.flag("dry_run")? == Some(true);
    let confirmed = params.flag("confirm")? == Some(true);
    let upgrade = params.flag("upgrade")? == Some(true);
    let follows = reach::stated(&mut params)?;
    let takes_back = params.flag("undo")? != Some(false);
    params.end()?;
    let mut held = all(workspace, orders, confirmed || dry_run)?;
    let given = held.len();
    reach::reach(workspace, &mut held)?;
    let followers = held.get(given..).map_or(&[][..], |held| held);
    reach::agreed(follows, followers, dry_run)?;
    let pending: Vec<&DocumentData> = held.iter().map(|one| &one.after).collect();
    let reports = held.iter().map(|one| one.report(workspace, &pending));
    let reports = reports.collect::<Result<Vec<_>, _>>()?;
    let written = if dry_run {
        None
    } else {
        Some(save(workspace, &held, upgrade)?)
    };
    let followed = held.iter().skip(given);
    let followed = followed.map(|one| text(&one.stamp.path)).collect();
    let undo = written
        .as_deref()
        .filter(|_| takes_back)
        .map(|bases| report::undo_set(workspace, &held, bases));
    let mut bases = written.iter().flatten().copied();
    let receipts = held.into_iter().zip(reports);
    // The set is taken back by its own undo: no document says one of its own.
    let receipts = receipts.map(|(one, report)| one.receipt(report, bases.next()).json());
    let mut result = Vec::from([
        ("documents", Json::List(receipts.collect())),
        ("followed", Json::List(followed)),
        ("written", Json::Bool(!dry_run)),
    ]);
    if takes_back {
        let undo = Option::into_iter(undo).fold(Json::Null, |_, held| held);
        result.push(("undo", undo));
    }
    Ok(Compiled::of(Verb::EditDocuments, false, result))
}
