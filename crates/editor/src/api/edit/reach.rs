//! What an edit of some documents asks of the rest of the project: the documents that
//! have to say a new name, closed or not, and the definitions that would be left naming
//! something that is taken away. The planning is that of the editor's window.

use super::super::access::Workspace;
use super::super::contract::{Code, DocumentStamp, Refusal, Revision};
use super::super::params::Params;
use super::super::project::{documents, going_on, read_document};
use super::super::query::restore;
use super::{Prepared, destination, report, written_text};
use crate::storage;
use builder::Json;
use visual::authoring::across::{self, Given};
use visual::authoring::uses::{Names, Renamed, Used, left_behind};
use visual::authoring::{Authoring, Impact};
use visual::document::DocumentData;
use visual::semantic::relations::Calculations;

/// A document of the project that the request did not name.
struct Other {
    stamp: DocumentStamp,
    before: Box<DocumentData>,
    held: Authoring,
    changed: bool,
}

fn refused(path: &str, why: &str) -> Refusal {
    Refusal::new(Code::EditRefused, [path, ": ", why].concat())
}

/// Every document of the project but those being edited. One that cannot be read
/// refuses: whether it needs to follow cannot be told.
fn rest(workspace: &Workspace, given: &[Prepared]) -> Result<Vec<Other>, Refusal> {
    let mut held: Vec<Other> = Vec::new();
    for named in documents(workspace)? {
        going_on(workspace)?;
        let path = named.map_err(|listed| match listed.read {
            Err(why) => why,
            Ok(_) => Refusal::new(Code::Unreadable, listed.path),
        })?;
        let found = workspace.locate(&path)?;
        let found = storage::resolve(&found).map_err(|error| super::write::failed(&path, error))?;
        if given.iter().any(|one| one.path == found) {
            continue;
        }
        let (stamp, before) = read_document(workspace, &path).map_err(|why| {
            let message = [
                &why.message,
                ". Whether it needs to follow cannot be told, so nothing was changed",
            ]
            .concat();
            Refusal::new(why.code, message)
        })?;
        let mut known = given.iter().map(|one| one.stamp.id);
        if known.any(|id| id == stamp.id) || held.iter().any(|other| other.stamp.id == stamp.id) {
            let why = "it has the identity of another document of the project";
            return Err(refused(&stamp.path, why));
        }
        let document = restore(&stamp.path, &before)?;
        held.push(Other {
            stamp,
            before,
            held: document,
            changed: false,
        });
    }
    Ok(held)
}

/// Do in `target` what the new names one step gave in `source` ask of it; whether it
/// changed. Its rows and columns follow together, so that two may trade names.
fn follow(
    target: &mut Authoring,
    source: &Authoring,
    renamed: &[Renamed],
    others: &[&Authoring],
    calculations: &Calculations,
) -> Result<bool, &'static str> {
    let mut changed = false;
    for held in renamed {
        if let Renamed::Declaration { symbol, old, new } = held {
            let given = Given {
                source,
                symbol: *symbol,
                old,
                new,
            };
            changed |= !across::takes(target, given, others)?.is_empty();
        }
    }
    let rows = renamed.iter();
    let rows = rows.filter(|held| !held.meant_elsewhere(others.iter().copied()));
    let rows: Vec<Renamed> = rows.cloned().collect();
    let planned = target.plan_carried(&rows, calculations);
    if let Some(plan) = planned.map_err(|error| error.message())? {
        target.commit(plan).map_err(|error| error.message())?;
        changed = true;
    }
    Ok(changed)
}

/// Give every document of the project the new names of the edited ones, in memory.
fn rename(given: &mut [Prepared], others: &mut [Other]) -> Result<(), Refusal> {
    let states = given.iter().map(|one| (&one.stamp.path, &one.held));
    let states = states.chain(others.iter().map(|one| (&one.stamp.path, &one.held)));
    let originals = states
        .map(|(path, held)| across::copy(held).map_err(|why| refused(path, why)))
        .collect::<Result<Vec<_>, _>>()?;
    let calculations = across::calculations(&originals);
    let edited = given.len();
    for source in 0..edited {
        let renames = given[source].renamed.clone();
        let rest = originals.iter().enumerate();
        let rest = rest.filter(|(at, _)| *at != source);
        let rest: Vec<&Authoring> = rest.map(|(_, held)| held).collect();
        for renamed in &renames {
            for (at, one) in given.iter_mut().enumerate() {
                // A document that is given whole is taken as it is given.
                if at == source || one.restored {
                    continue;
                }
                let from = &originals[source];
                follow(&mut one.held, from, renamed, &rest, &calculations)
                    .map_err(|why| refused(&one.stamp.path, why))?;
            }
            for one in others.iter_mut() {
                let from = &originals[source];
                one.changed |= follow(&mut one.held, from, renamed, &rest, &calculations)
                    .map_err(|why| refused(&one.stamp.path, why))?;
            }
        }
    }
    Ok(())
}

/// Whether an edit took a column away from a structure the document declares.
fn dropped(one: &Prepared) -> bool {
    let now = one.held.symbols();
    let structures = one.before.symbols.structures.iter();
    let mut own = structures.filter(|held| held.source.is_here());
    own.any(|held| {
        let after = now.structure(held.id);
        after.is_some_and(|after| {
            let mut fields = held.fields.iter();
            fields.any(|field| after.fields.iter().all(|kept| kept.id != field.id))
        })
    })
}

/// Take again, in every document that still holds a column that is gone, what it borrows:
/// the file does not keep a second copy of it. What would remove nodes, connections or
/// values stays as it is held, and its `FW0029` says so.
fn retake(given: &mut [Prepared], others: &mut [Other]) -> Result<(), Refusal> {
    let states = given.iter().map(|one| &one.held);
    let states: Vec<&Authoring> = states.chain(others.iter().map(|one| &one.held)).collect();
    let loans = states.iter().map(|held| {
        let open = |id| states.iter().copied().find(|one| one.id() == id);
        if held.removed_columns(open).is_empty() {
            Vec::new()
        } else {
            held.stale_loans(open)
        }
    });
    let mut loans: Vec<_> = loans.collect();
    let theirs = loans.split_off(given.len());
    for (one, loans) in given.iter_mut().zip(loans) {
        // A document that is given whole is taken as it is given.
        if !one.restored {
            let taken = one.held.take_again(loans);
            taken.map_err(|error| refused(&one.stamp.path, error.message()))?;
        }
    }
    for (one, loans) in others.iter_mut().zip(theirs) {
        let taken = one.held.take_again(loans);
        one.changed |= taken.map_err(|error| refused(&one.stamp.path, error.message()))?;
    }
    Ok(())
}

/// Why something cannot be taken away, with every use that would be left of it.
fn in_use(workspace: &Workspace, used: &[Used], paths: &[&str]) -> Refusal {
    let most = workspace.limits().items;
    let uses = used.iter().take(most).map(|used| {
        let path = paths.get(used.document).map_or("?", |path| path);
        [&*used.name, " is used by ", path, ": ", &used.place].concat()
    });
    let mut message = uses.collect::<Vec<_>>().join("; ");
    message.push_str(". Change what uses it in the same request");
    Refusal::new(Code::InUse, message)
}

/// Add to `given` what the other documents of the project do to follow its edits, and
/// refuse the whole when a use would be left of something they take away.
pub(super) fn reach(workspace: &Workspace, given: &mut Vec<Prepared>) -> Result<(), Refusal> {
    let touched = given.iter().any(|one| {
        let lost = one.names.lost(&Names::of(&one.held));
        lost || !one.renamed.is_empty()
    });
    let dropped = given.iter().any(dropped);
    if !touched && !dropped {
        return Ok(());
    }
    let mut others = rest(workspace, given)?;
    rename(given, &mut others)?;
    let before: Vec<Names> = given.iter().map(|one| one.names.clone()).collect();
    let after = given.iter().map(|one| &one.held);
    let after: Vec<&Authoring> = after.chain(others.iter().map(|one| &one.held)).collect();
    let used = left_behind(&before, &after).map_err(|why| Refusal::new(Code::EditRefused, why))?;
    if !used.is_empty() {
        let paths = given.iter().map(|one| one.stamp.path.as_str());
        let paths = paths.chain(others.iter().map(|one| one.stamp.path.as_str()));
        return Err(in_use(workspace, &used, &paths.collect::<Vec<_>>()));
    }
    if dropped {
        retake(given, &mut others)?;
    }
    for one in given.iter_mut() {
        let after = one.held.snapshot();
        one.after = after.map_err(|error| refused(&one.stamp.path, error.message()))?;
        one.bytes = written_text(workspace, &one.after)?;
    }
    for other in others.into_iter().filter(|other| other.changed) {
        let (path, _) = destination(workspace, &other.stamp.path)?;
        let after = other.held.snapshot();
        let after = after.map_err(|error| refused(&other.stamp.path, error.message()))?;
        given.push(Prepared {
            path,
            bytes: written_text(workspace, &after)?,
            names: Names::of(&other.held),
            stamp: other.stamp,
            before: other.before,
            held: other.held,
            after,
            steps: report::steps(&[], Impact::default()),
            renamed: Vec::new(),
            restored: false,
            inverse: None,
        });
    }
    Ok(())
}

/// The documents a request states that follow it, when it states them.
pub(super) type Stated = Option<Vec<(String, Revision)>>;

/// `follows`: the path and revision of each document that follows.
pub(super) fn stated(params: &mut Params) -> Result<Stated, Refusal> {
    let Some(held) = params.take("follows") else {
        return Ok(None);
    };
    let Json::List(held) = held else {
        return Err(super::super::params::wrong("follows", "a list"));
    };
    let read = held.into_iter().map(|held| {
        let mut held = Params::within("follows", held)?;
        let path = held.text("path")?;
        let revision = held.revision()?.ok_or_else(|| {
            let why = "A document that follows states its revision";
            Refusal::new(Code::Malformed, why)
        })?;
        held.end()?;
        Ok((path, revision))
    });
    read.collect::<Result<Vec<_>, _>>().map(Some)
}

/// Writing takes the documents that follow to be the stated ones, each at its revision.
pub(super) fn agreed(stated: Stated, followers: &[Prepared], dry_run: bool) -> Result<(), Refusal> {
    let Some(mut stated) = stated else {
        if dry_run || followers.is_empty() {
            return Ok(());
        }
        let listed = followers
            .iter()
            .map(|one| match one.stamp.revision.json().write() {
                Some(revision) => [&one.stamp.path, " at ", &revision].concat(),
                None => one.stamp.path.clone(),
            });
        let message = [
            "This also changes ",
            &listed.collect::<Vec<_>>().join(", "),
            ". State them in `follows`, as a dry run lists them",
        ]
        .concat();
        return Err(Refusal::new(Code::ConfirmationRequired, message));
    };
    let mut found: Vec<(&str, Revision)> = followers
        .iter()
        .map(|one| (one.stamp.path.as_str(), one.stamp.revision))
        .collect();
    found.sort_by(|first, second| first.0.cmp(second.0));
    stated.sort_by(|first, second| first.0.cmp(&second.0));
    let stated = stated.iter().map(|(path, held)| (path.as_str(), *held));
    if stated.eq(found) {
        return Ok(());
    }
    let why = "The documents that follow are not those stated, or changed since";
    Err(Refusal::new(Code::StaleRevision, why))
}
