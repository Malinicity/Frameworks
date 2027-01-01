//! What the editor's dialogs do about the project itself: its settings, its
//! assets, a new project beside it and the unsaved work of an editor, which is
//! only read.

use super::access::{Permission, Workspace};
use super::compile::Compiled;
use super::contract::{Code, Refusal, Revision, Verb, identity, object, text};
use super::input;
use super::making::state;
use super::params::{Params, wrong};
use super::project::{going_on, spelled};
use super::query::count;
use crate::storage::{self, Base};
use crate::studio::{self, AskedSettings, Kept};
use builder::{InputAction, Json, LayerChange, LayerKind, LayerNames, Writer};
use compiler::WorldLimit;
use std::path::{Path, PathBuf};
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
        (
            "actions",
            input::shown(&held.actions, workspace.limits().items),
        ),
        ("limits", chosen(&held.limits)),
        ("layers", layers(&held.layers)),
        ("display", Json::Object(held.display.into_iter().collect())),
        (
            "application",
            Json::Object(held.application.into_iter().collect()),
        ),
    ]);
    Ok(Compiled::of(Verb::ReadSettings, false, result))
}

/// The chosen capacities of the world, by name: a number, or the text the file
/// holds when it is not one.
fn chosen(limits: &[(WorldLimit, String)]) -> Json {
    let held = limits.iter().map(|(limit, value)| {
        let value = value.trim();
        let shown = if value.parse::<u32>().is_ok() {
            Json::Number(value.into())
        } else {
            text(value)
        };
        (limit.name().to_owned(), shown)
    });
    Json::Object(held.collect())
}

/// One capacity asked for: a whole number, or null for the default.
fn capacity((name, value): (String, Json)) -> Result<(WorldLimit, Option<u32>), Refusal> {
    let why = || wrong("limits", "capacity names, each a whole number or null");
    let limit = WorldLimit::named(&name).ok_or_else(why)?;
    let value = match value {
        Json::Null => None,
        Json::Number(held) => Some(held.parse().map_err(|_| why())?),
        _ => return Err(why()),
    };
    Ok((limit, value))
}

/// The layers that have a name: by set, then by number.
fn layers(names: &LayerNames) -> Json {
    let sets = LayerKind::ALL.into_iter().filter_map(|kind| {
        let named = names.iter().filter(|((held, _), _)| *held == kind);
        let named: Vec<_> = named
            .map(|((_, number), name)| (number.to_string(), text(name)))
            .collect();
        (!named.is_empty()).then(|| (kind.name().to_owned(), Json::Object(named)))
    });
    Json::Object(sets.collect())
}

/// The layers one set asks to name: each a number, to a name or null.
fn named((set, held): (String, Json)) -> Result<Vec<LayerChange>, Refusal> {
    let why = || {
        wrong(
            "layers",
            "sets such as 3d_physics, each layer numbers to a name or null",
        )
    };
    let kind = LayerKind::named(&set).ok_or_else(why)?;
    let Json::Object(held) = held else {
        return Err(why());
    };
    let layer = |(number, name): (String, Json)| {
        let number = number.parse::<u8>().map_err(|_| why())?;
        match name {
            Json::Null => Ok(((kind, number), None)),
            Json::Text(name) => Ok(((kind, number), Some(name))),
            _ => Err(why()),
        }
    };
    held.into_iter().map(layer).collect()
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
    let actions = match params.take("actions") {
        None => None,
        Some(Json::List(held)) => Some(held),
        Some(_) => return Err(wrong("actions", "a list")),
    };
    let limits = match params.take("limits") {
        None => Vec::new(),
        Some(Json::Object(held)) => held.into_iter().map(capacity).collect::<Result<_, _>>()?,
        Some(_) => return Err(wrong("limits", "an object of capacity names")),
    };
    let layers = match params.take("layers") {
        None => Vec::new(),
        Some(Json::Object(held)) => {
            let sets = held.into_iter().map(named);
            sets.collect::<Result<Vec<_>, _>>()?.concat()
        }
        Some(_) => return Err(wrong("layers", "an object of layer sets")),
    };
    let display = match params.take("display") {
        None => Vec::new(),
        Some(Json::Object(held)) => held.into_iter().collect(),
        Some(_) => return Err(wrong("display", "an object of display settings")),
    };
    let application = match params.take("application") {
        None => Vec::new(),
        Some(Json::Object(held)) => held.into_iter().collect(),
        Some(_) => return Err(wrong("application", "an object of images")),
    };
    let dry_run = params.flag("dry_run")? == Some(true);
    params.end()?;
    let path = workspace.locate_for_writing("project.godot")?;
    let actions = actions.map(|asked| mapped(workspace, expected, asked));
    let actions = actions.transpose()?;
    let toolchain = workspace.toolchain();
    // Only new events run the engine, in a temporary project of Frameworks.
    let mut scratch = PathBuf::new();
    let mut engine = None;
    if actions.as_deref().is_some_and(input::new_events) {
        workspace.require(Permission::Execute)?;
        let why = "The command was not given the engine with --godot";
        let godot = toolchain.godot.as_deref();
        engine = Some(godot.ok_or_else(|| Refusal::new(Code::NotFound, why))?);
        scratch = state(workspace)?.join("build");
        going_on(workspace)?;
    }
    let writer = Writer {
        engine,
        scratch: &scratch,
        cancel: &toolchain.cancel,
    };
    let scene = scene.as_ref().map(|held| held.as_deref());
    let asked = AskedSettings {
        name: name.as_deref(),
        main_scene: scene,
        input: actions,
        layers,
        display,
        application,
    };
    let root = workspace.folder().path();
    let done = studio::change_settings(root, expected.0, asked, &limits, &writer, dry_run);
    let changed = done.map_err(|kept| match kept {
        Kept::Stale => stale(),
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

fn stale() -> Refusal {
    let why = "project.godot changed since the revision that was expected";
    Refusal::new(Code::StaleRevision, why)
}

/// The input map `asked` makes of the one at the revision `expected`.
fn mapped(
    workspace: &Workspace,
    expected: Revision,
    asked: Vec<Json>,
) -> Result<Vec<InputAction>, Refusal> {
    let held = studio::shown_settings(workspace.folder().path());
    let held = held.map_err(refused(Code::Unreadable))?;
    if held.base != expected.0 {
        return Err(stale());
    }
    input::changed(&held.actions, asked)
}

/// `list_assets`: the scenes, resources, imported files and videos of the project.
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

/// `create_project`: a new folder beside the project of the session, or inside
/// the folder of a session that holds no project. Nothing is opened and no
/// trust is recorded.
pub(super) fn create(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let name = params.text("name")?;
    let three = match params.optional_text("template")?.as_deref() {
        None | Some("2d") => false,
        Some("3d") => true,
        Some(_) => return Err(wrong("template", "\"2d\" or \"3d\"")),
    };
    params.end()?;
    let held = workspace.folder().path();
    let beside = match workspace.project() {
        Ok(()) => held.parent(),
        Err(_) => Some(held),
    };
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
