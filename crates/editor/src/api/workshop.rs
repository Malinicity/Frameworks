//! What the editor's dialogs do about the project itself: its settings, its
//! assets, a new project beside it and the unsaved work of an editor, which is
//! only read.

use super::access::Workspace;
use super::compile::Compiled;
use super::contract::{Code, Refusal, Revision, Verb, identity, object, text};
use super::making::state;
use super::params::{Params, wrong};
use super::project::{going_on, spelled};
use super::query::count;
use crate::storage::{self, Base};
use crate::studio::{self, Kept};
use builder::Json;
use std::path::Path;
use visual::document::encode;

fn refused(code: Code) -> impl FnOnce(String) -> Refusal {
    move |why| Refusal::new(code, why)
}

/// `read_settings`: what Project Settings shows.
pub(super) fn settings(workspace: &Workspace, params: Params) -> Result<Compiled, Refusal> {
    params.end()?;
    let held = studio::shown_settings(workspace.folder().path());
    let held = held.map_err(refused(Code::Unreadable))?;
    let scenes = held.scenes.iter().take(workspace.limits().documents);
    let scenes = scenes.map(|path| text(path)).collect();
    let result = Vec::from([
        ("revision", Revision(held.base).json()),
        ("name", text(&held.name)),
        (
            "main_scene",
            held.main_scene.as_deref().map_or(Json::Null, text),
        ),
        ("scenes", Json::List(scenes)),
    ]);
    Ok(Compiled::of(Verb::ReadSettings, false, result))
}

/// `change_settings`, from the revision `read_settings` answered.
pub(super) fn change(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let expected = params.revision()?.ok_or_else(|| {
        let why = "The revision of the settings is missing: read_settings answers it";
        Refusal::new(Code::Malformed, why)
    })?;
    let name = params.optional_text("name")?;
    let scene = match params.take("main_scene") {
        None => None,
        Some(Json::Null) => Some(None),
        Some(Json::Text(path)) => Some(Some(path)),
        Some(_) => return Err(wrong("main_scene", "the path of a scene, or null")),
    };
    let dry_run = params.flag("dry_run")? == Some(true);
    params.end()?;
    let path = workspace.locate_for_writing("project.godot")?;
    let scene = scene.as_ref().map(|held| held.as_deref());
    let asked = (name.as_deref(), scene);
    let done = studio::change_settings(workspace.folder().path(), expected.0, asked, dry_run);
    let changed = done.map_err(|kept| match kept {
        Kept::Stale => {
            let why = "project.godot changed since the revision that was expected";
            Refusal::new(Code::StaleRevision, why)
        }
        Kept::Refused(why) => Refusal::new(Code::EditRefused, why),
        Kept::Failed(why) => Refusal::new(Code::WriteFailed, why),
    })?;
    let bytes = std::fs::read(path).map_err(|error| error.to_string());
    let bytes = bytes.map_err(refused(Code::Unreadable))?;
    let result = Vec::from([
        ("changed", Json::Bool(changed)),
        ("written", Json::Bool(changed && !dry_run)),
        ("revision", Revision(Base::of(&bytes)).json()),
    ]);
    Ok(Compiled::of(Verb::ChangeSettings, false, result))
}

/// `list_assets`: the scenes, resources and imported files of the project.
pub(super) fn assets(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let window = params.window(workspace.limits().items)?;
    params.end()?;
    going_on(workspace)?;
    let held = studio::listed_assets(workspace.folder().path());
    let (assets, broken) = held.map_err(refused(Code::Unreadable))?;
    let page = assets.iter().skip(window.offset).take(window.limit);
    let page: Vec<_> = page
        .map(|asset| {
            object([
                ("path", text(&asset.path)),
                ("uid", text(&asset.uid)),
                ("class", text(&asset.class)),
            ])
        })
        .collect();
    let next = window.offset.saturating_add(page.len());
    let next = if next < assets.len() {
        count(next)
    } else {
        Json::Null
    };
    let broken = broken.iter().take(window.limit);
    let broken = broken.map(|(path, why)| object([("path", text(path)), ("why", text(why))]));
    let result = Vec::from([
        ("total", count(assets.len())),
        ("next", next),
        ("assets", Json::List(page)),
        ("unread", Json::List(broken.collect())),
    ]);
    Ok(Compiled::of(Verb::ListAssets, false, result))
}

/// `create_project`: a new folder beside the project of the session. Nothing is
/// opened and no trust is recorded.
pub(super) fn create(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let name = params.text("name")?;
    let three = match params.optional_text("template")?.as_deref() {
        None | Some("2d") => false,
        Some("3d") => true,
        Some(_) => return Err(wrong("template", "\"2d\" or \"3d\"")),
    };
    params.end()?;
    let beside = workspace.folder().path().parent();
    let beside = beside.ok_or_else(|| {
        let why = "The project has no folder around it";
        Refusal::new(Code::NotFound, why)
    })?;
    let state = state(workspace)?;
    going_on(workspace)?;
    let made = studio::new_project((&name, three), beside, &state);
    let (root, written) = made.map_err(refused(Code::WriteFailed))?;
    let written = written.iter().map(|path| text(path)).collect();
    let result = Vec::from([
        ("root", text(&storage::display(&root))),
        ("files", Json::List(written)),
    ]);
    Ok(Compiled::of(Verb::CreateProject, false, result))
}

/// Where in the project `file` is, when it is in it.
fn within(workspace: &Workspace, file: &Path) -> Option<String> {
    let there = storage::resolve(file).ok();
    let file = there.as_deref().map_or(file, |held| held);
    let relative = file.strip_prefix(workspace.folder().path()).ok()?;
    spelled(relative)
}

/// `read_drafts`: what editors have not saved of this project's documents. A
/// draft of a document that was never saved names no project and is not told.
pub(super) fn drafts(workspace: &Workspace, params: Params) -> Result<Compiled, Refusal> {
    params.end()?;
    let folder = state(workspace)?.join("recovery");
    let held = storage::draft::peek(&folder);
    let held = held.map_err(|error| Refusal::new(Code::Unreadable, error.message()))?;
    let mut drafts = Vec::new();
    for (draft, open) in held {
        let Some(origin) = draft.origin else {
            continue;
        };
        let Some(path) = within(workspace, &origin.path) else {
            continue;
        };
        let written = encode(&draft.document).map_err(|_| {
            let why = [&path, ": the draft cannot be written out"].concat();
            Refusal::new(Code::Unreadable, why)
        })?;
        drafts.push(object([
            ("path", text(&path)),
            ("document", identity(draft.document.id)),
            ("open", Json::Bool(open)),
            ("made_from", Revision(origin.base).json()),
            ("text", text(&written)),
        ]));
    }
    let result = Vec::from([("drafts", Json::List(drafts))]);
    Ok(Compiled::of(Verb::ReadDrafts, false, result))
}
