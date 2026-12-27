//! Settling the saves of the project that were cut off: sets of documents, from
//! their journals, and changes of its scenes and resources, from their record.
//! It is what the editor does when it opens the project.

use super::access::Workspace;
use super::compile::Compiled;
use super::contract::{Code, Refusal, Verb, object, text};
use super::making::state;
use super::params::Params;
use super::project::spelled;
use crate::storage::journal::{self, Recovered};
use crate::storage::resource_tools::{Recovery, recorded, recover_project};
use crate::storage::{self, Disk, StoreError};
use builder::Json;
use std::path::{Path, PathBuf};

fn failed(error: StoreError) -> Refusal {
    Refusal::new(Code::RecoveryRequired, error.said())
}

fn listed(root: &Path, paths: &[PathBuf]) -> Json {
    let paths = paths.iter().filter_map(|path| {
        let relative = path.strip_prefix(root).ok()?;
        spelled(relative).map(Json::Text)
    });
    Json::List(paths.collect())
}

/// What became of one journal, and whether it is settled.
fn settled(root: &Path, held: &Recovered) -> (Json, bool) {
    let (outcome, files, done) = match held {
        Recovered::Completed(files) | Recovered::Adopted(files) => {
            ("completed", files.clone(), true)
        }
        Recovered::Conflicted { path, .. } => ("conflicted", Vec::from([path.clone()]), false),
        Recovered::Deferred { path, .. } => ("deferred", Vec::from([path.clone()]), false),
        // Only the person at the editor can say it is one of theirs.
        Recovered::Unproven { files, .. } => ("unproven", files.clone(), false),
        Recovered::Unreadable(_) => ("unreadable", Vec::new(), false),
        Recovered::Foreign(_) => ("foreign", Vec::new(), false),
        Recovered::Unlisted { .. } => ("unlisted", Vec::new(), false),
        Recovered::Remaining { .. } => ("remaining", Vec::new(), false),
    };
    let held = object([("outcome", text(outcome)), ("files", listed(root, &files))]);
    (held, done)
}

fn changed(held: &Recovery) -> (Json, bool) {
    let (outcome, files, done) = match held {
        Recovery::Clean => ("clean", Vec::new(), true),
        Recovery::Reversed => ("reversed", Vec::new(), true),
        Recovery::Finished => ("finished", Vec::new(), true),
        Recovery::Uncleared(_) => ("uncleared", Vec::new(), false),
        Recovery::Conflict(files) => {
            let files = files.iter().map(|file| text(file)).collect();
            ("conflict", files, false)
        }
    };
    let held = object([("outcome", text(outcome)), ("files", Json::List(files))]);
    (held, done)
}

/// `recover`.
pub(super) fn recover(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let dry_run = params.flag("dry_run")? == Some(true);
    let confirmed = params.flag("confirm")? == Some(true);
    params.end()?;
    let state = state(workspace)?;
    let journals = state.join("journals");
    let project = workspace.folder().path();
    let root = storage::resolve(project).map_err(failed)?;
    let waiting = journal::within(&Disk, &journals, &root).map_err(failed)?;
    let record = recorded(&state, project).map_err(failed)?;
    let (mut saves, mut files, mut done) = (Vec::new(), Json::Null, true);
    if dry_run {
        saves.extend(waiting.iter().map(|(_, paths)| {
            object([
                ("outcome", text("waiting")),
                ("files", listed(&root, paths)),
            ])
        }));
        if record {
            files = object([("outcome", text("waiting"))]);
        }
    } else if record || !waiting.is_empty() {
        if !confirmed {
            let why =
                "Settling writes files of the project: confirm says it may, dry_run what waits";
            return Err(Refusal::new(Code::ConfirmationRequired, why));
        }
        for held in journal::recover_within(&Disk, &journals, &root).map_err(failed)? {
            let (held, settled) = settled(&root, &held);
            saves.push(held);
            done &= settled;
        }
        if record {
            let held = recover_project(&state, project).map_err(failed)?;
            let (held, settled) = changed(&held);
            files = held;
            done &= settled;
        }
    }
    let result = Vec::from([
        ("saves", Json::List(saves)),
        ("files", files),
        ("written", Json::Bool(!dry_run)),
    ]);
    Ok(Compiled::of(Verb::Recover, !done, result))
}
