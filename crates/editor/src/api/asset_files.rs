//! `list_unused_assets` and `delete_assets`: the asset files nothing names, and taking some away,
//! never one a file of the project names.

use super::access::Workspace;
use super::compile::Compiled;
use super::contract::{Code, Refusal, Revision, Verb, object, text};
use super::making::state;
use super::params::{Params, wrong};
use super::project::going_on;
use super::query::count;
use crate::storage::{self, Base};
use crate::studio::delete_assets;
use builder::{Json, Kept, Removal};

fn refused(why: Kept) -> Refusal {
    let code = match why {
        Kept::Missing(_) => Code::NotFound,
        Kept::Protected(_) => Code::Protected,
        Kept::Unread(_) => Code::Unreadable,
    };
    Refusal::new(code, why.to_string())
}

fn file(path: &str, size: u64) -> Json {
    let size = Json::Number(size.to_string().into());
    object([("path", text(path)), ("size", size)])
}

/// `list_unused_assets`: the asset files no file of the project names.
pub(super) fn unused(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let window = params.window(workspace.limits().items)?;
    params.end()?;
    going_on(workspace)?;
    let root = workspace.folder().path();
    let found = builder::unused_assets(root, &workspace.toolchain().cancel);
    let found = found.map_err(|why| Refusal::new(Code::Unreadable, why))?;
    let page = found.assets.iter().skip(window.offset).take(window.limit);
    let page: Vec<_> = page.map(|held| file(&held.path, held.size)).collect();
    let next = window.offset.saturating_add(page.len());
    let next = if next < found.assets.len() {
        count(next)
    } else {
        Json::Null
    };
    let unread = found.unread.iter().take(window.limit);
    let result = Vec::from([
        ("total", count(found.assets.len())),
        ("next", next),
        ("assets", Json::List(page)),
        ("unread_total", count(found.unread.len())),
        (
            "unread",
            Json::List(unread.map(|path| text(path)).collect()),
        ),
    ]);
    Ok(Compiled::of(Verb::ListUnusedAssets, false, result))
}

fn shown(found: &Removal) -> [(&'static str, Json); 2] {
    let files = found.files.iter().map(|held| file(&held.path, held.size));
    let used = found.used.iter().map(|used| {
        let by = used.by.iter().map(|by| {
            let read = ("read", Json::Bool(by.read));
            object([("path", text(&by.path)), read])
        });
        object([("path", text(&used.path)), ("by", Json::List(by.collect()))])
    });
    [
        ("files", Json::List(files.collect())),
        ("used", Json::List(used.collect())),
    ]
}

/// `delete_assets`: the files named, each with the sidecars beside it, from the revision a dry run
/// answered. A copy of each stays in the editor's folder.
pub(super) fn delete(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let what = "a list of res:// paths";
    let asked = params.list("paths")?;
    let asked = asked.into_iter().map(|held| match held {
        Json::Text(path) => Ok(path),
        _ => Err(wrong("paths", what)),
    });
    let asked: Vec<String> = asked.collect::<Result<_, _>>()?;
    let expected = params.revision()?;
    let dry_run = params.flag("dry_run")? == Some(true);
    let confirm = params.flag("confirm")? == Some(true);
    params.end()?;
    if asked.is_empty() {
        return Err(wrong("paths", what));
    }
    going_on(workspace)?;
    for path in &asked {
        workspace.locate_for_writing(path.trim_start_matches("res://"))?;
    }
    let root = workspace.folder().path();
    let cancel = &workspace.toolchain().cancel;
    let found = builder::asset_removal(root, &asked, cancel).map_err(refused)?;
    let revision = Revision(Base::of(found.manifest().as_bytes()));
    let mut kept = Json::Null;
    if !dry_run {
        let expected = expected.ok_or_else(|| {
            let why = "The revision is missing: dry_run answers it";
            Refusal::new(Code::Malformed, why)
        })?;
        if expected != revision {
            let why = "The files changed since the revision that was expected";
            return Err(Refusal::new(Code::StaleRevision, why));
        }
        if let Some(why) = found.held() {
            return Err(Refusal::new(Code::InUse, why));
        }
        if !confirm {
            let why = "This takes files away: confirm says it may, dry_run what it would do";
            return Err(Refusal::new(Code::ConfirmationRequired, why));
        }
        let folder = delete_assets(root, &asked, &found, &state(workspace)?)
            .map_err(|why| Refusal::new(Code::WriteFailed, why))?;
        kept = Json::Text(storage::display(&folder));
    }
    let mut result = Vec::from(shown(&found));
    result.extend([
        ("revision", revision.json()),
        ("kept", kept),
        ("written", Json::Bool(!dry_run)),
    ]);
    Ok(Compiled::of(Verb::DeleteAssets, false, result))
}
