//! The Scene panel over the interface. A scene is read without the engine; the engine is
//! asked about a copy, so composing only says what would change until `apply` writes that,
//! and only that, into the history of the session.

use super::access::{Permission, Workspace};
use super::compile::Compiled;
use super::contract::{Code, Refusal, Revision, Verb, object, text};
use super::making::{admitted, stopped};
use super::params::{Params, wrong};
use super::project::going_on;
use super::query::count;
use super::scene_edits;
use super::tools::{identity, inside, proposed};
use crate::storage::Base;
use crate::studio::{Making, Replayed};
use builder::{
    ComposeError, Json, Origin, Profile, Property, PropertyValue, Route, SceneEdit, SceneNode,
    Scenes, ValueKind, Waypoint,
};
use std::io::ErrorKind;
use std::path::PathBuf;

/// A scene of text of the project, as a request names it.
struct Named {
    /// `res://….tscn`.
    scene: String,
    relative: String,
}

fn named(workspace: &Workspace, scene: String) -> Result<Named, Refusal> {
    inside(workspace, &scene)?;
    let relative = scene.strip_prefix("res://");
    let relative = relative.filter(|held| held.ends_with(".tscn"));
    let relative = relative
        .ok_or_else(|| wrong("scene", "a scene of text, as res://….tscn"))?
        .to_owned();
    workspace.as_on_disk(&relative)?;
    Ok(Named { scene, relative })
}

/// Refuse a file that an edit gives a node in another case than the disk's.
fn given(workspace: &Workspace, edits: &[SceneEdit]) -> Result<(), Refusal> {
    for held in edits {
        let paths = match held {
            SceneEdit::Instance { scene: path, .. }
            | SceneEdit::Set {
                value: PropertyValue::Resource(path),
                ..
            } => std::slice::from_ref(path),
            SceneEdit::Set {
                value: PropertyValue::Resources(paths),
                ..
            } => paths.as_slice(),
            _ => continue,
        };
        for path in paths {
            // What is not a file of the project is refused by composing.
            let relative = path.strip_prefix("res://");
            if let Some(relative) = relative.filter(|held| workspace.locate(held).is_ok()) {
                workspace.as_on_disk(relative)?;
            }
        }
    }
    Ok(())
}

/// What the file at `path` of the project holds now.
fn revised(workspace: &Workspace, path: &str) -> Result<Revision, Refusal> {
    let file: PathBuf = workspace.locate(path)?;
    let bytes = std::fs::read(file).map_err(|error| {
        let code = if error.kind() == ErrorKind::NotFound {
            Code::NotFound
        } else {
            Code::Unreadable
        };
        Refusal::new(code, [path, ": ", &error.to_string()].concat())
    })?;
    Ok(Revision(Base::of(&bytes)))
}

fn editable(workspace: &Workspace, relative: &str) -> bool {
    workspace.locate_for_writing(relative).is_ok()
}

fn node(held: &SceneNode) -> Json {
    let (origin, from) = match &held.origin {
        Origin::Here => ("here", Json::Null),
        Origin::Instance(scene) => ("instance", text(scene)),
        Origin::Within => ("within", Json::Null),
        Origin::Inherited(scene) => ("inherited", text(scene)),
    };
    let class = held.held.as_ref().map(|held| held.class.as_str());
    let script = held.held.as_ref().and_then(|held| held.script.as_deref());
    object([
        ("path", text(&held.path)),
        ("class", class.map_or(Json::Null, text)),
        ("script", script.map_or(Json::Null, text)),
        ("origin", text(origin)),
        ("from", from),
    ])
}

fn property(held: &Property) -> Json {
    let none: &[String] = &[];
    let (sort, classes, size) = match &held.kind {
        ValueKind::Bool => ("bool", none, None),
        ValueKind::Int => ("int", none, None),
        ValueKind::Float => ("float", none, None),
        ValueKind::Text => ("text", none, None),
        ValueKind::Texts => ("texts", none, None),
        ValueKind::Numbers(size) | ValueKind::Packed(size) => ("numbers", none, Some(*size)),
        ValueKind::Resource(classes) => ("resource", classes.as_slice(), None),
        ValueKind::Resources(classes) => ("resources", classes.as_slice(), None),
        ValueKind::Node(classes) => ("node", classes.as_slice(), None),
        ValueKind::Nodes(classes) => ("nodes", classes.as_slice(), None),
        ValueKind::Other => ("other", none, None),
    };
    object([
        ("name", text(&held.name)),
        ("type", text(sort)),
        (
            "classes",
            Json::List(classes.iter().map(|held| text(held)).collect()),
        ),
        ("size", size.map_or(Json::Null, count)),
        (
            "list",
            Json::Bool(matches!(held.kind, ValueKind::Packed(_))),
        ),
        (
            "creatable",
            Json::List(held.creatable.iter().map(|held| text(held)).collect()),
        ),
        ("value", text(&held.value)),
        ("inherited", text(&held.inherited)),
        ("overridden", Json::Bool(held.overridden)),
    ])
}

/// The engine would not answer: cancelled, refused by the scene or failed.
fn kept(workspace: &Workspace, making: &Making, error: ComposeError) -> Refusal {
    match error {
        ComposeError::Cancelled => Refusal::new(Code::Cancelled, error.to_string()),
        ComposeError::Refused(why) => Refusal::new(Code::EditRefused, why.to_string()),
        ComposeError::Failed(why) => failed(workspace, making, why, Code::ToolFailed),
    }
}

/// What `stopped` says of `why`, with `otherwise` for a failure that is no build's.
fn failed(workspace: &Workspace, making: &Making, why: String, otherwise: Code) -> Refusal {
    let refusal = stopped(workspace, making, why);
    match refusal.code {
        Code::BuildFailed => Refusal::new(otherwise, refusal.message),
        _ => refusal,
    }
}

/// One end of a way: the path of a node, or two or three numbers.
fn end(params: &mut Params, name: &str) -> Result<Waypoint, Refusal> {
    let expected = || {
        wrong(
            name,
            "the path of a node, or a list of two or three numbers",
        )
    };
    match params.given(name)? {
        Json::Text(node) => Ok(Waypoint::Node(node)),
        Json::List(held) if matches!(held.len(), 2 | 3) => held
            .iter()
            .map(|held| scene_edits::decimal(name, held))
            .collect::<Result<_, _>>()
            .map(Waypoint::Point),
        _ => Err(expected()),
    }
}

/// The two ends `route` names, when it is given.
fn ends(params: &mut Params) -> Result<Option<(Waypoint, Waypoint)>, Refusal> {
    let Some(held) = params.take("route") else {
        return Ok(None);
    };
    let mut held = Params::within("route", held)?;
    let ends = (end(&mut held, "from")?, end(&mut held, "to")?);
    held.end()?;
    Ok(Some(ends))
}

fn way(found: &Route) -> Json {
    let number = |held: f64| Json::Number(held.to_string().into_boxed_str());
    let point = |held: &Vec<f64>| Json::List(held.iter().map(|held| number(*held)).collect());
    object([
        ("reaches", Json::Bool(found.reaches)),
        ("length", number(found.length)),
        ("from_off", number(found.from_off)),
        ("to_off", number(found.to_off)),
        (
            "points",
            Json::List(found.points.iter().map(point).collect()),
        ),
    ])
}

/// `inspect_scene`: the nodes of a scene; with `node`, what its properties hold; with `route`,
/// the way between two places.
pub(super) fn inspect(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let scene = params.text("scene")?;
    let wanted = params.optional_text("node")?;
    let window = params.window(workspace.limits().items)?;
    let from: Option<usize> = params.optional("properties_offset")?;
    let asked = ends(&mut params)?;
    params.end()?;
    if wanted.is_none() && from.is_some() {
        return Err(wrong("properties_offset", "given with node"));
    }
    let named = named(workspace, scene)?;
    if wanted.is_some() || asked.is_some() {
        workspace.require(Permission::Execute)?;
    }
    going_on(workspace)?;
    let revision = revised(workspace, &named.relative)?;
    let cancel = &workspace.toolchain().cancel;
    let scenes = Scenes::read(workspace.folder().path(), cancel);
    going_on(workspace)?;
    let scenes = scenes.map_err(|error| Refusal::new(Code::Unreadable, error.to_string()))?;
    let held = scenes.assets().into_iter();
    let held = held
        .filter(|held| held.path == named.scene)
        .find(|held| !held.nodes.is_empty());
    let held = held.ok_or_else(|| {
        let why = [&named.scene, " cannot be read as a scene"].concat();
        Refusal::new(Code::Unreadable, why)
    })?;
    let page = held.nodes.iter().skip(window.offset).take(window.limit);
    let page: Vec<_> = page.map(node).collect();
    let next = window.offset.saturating_add(page.len());
    let next = if next < held.nodes.len() {
        count(next)
    } else {
        Json::Null
    };
    let mut result = Vec::from([
        ("scene", text(&named.scene)),
        ("revision", revision.json()),
        ("editable", Json::Bool(editable(workspace, &named.relative))),
        ("total", count(held.nodes.len())),
        ("next", next),
        ("nodes", Json::List(page)),
    ]);
    if let Some(wanted) = wanted {
        let making = admitted(workspace, Profile::Debug)?;
        let read = making.inspect_scene(&named.scene, &wanted, cancel);
        let read = read.map_err(|error| kept(workspace, &making, error))?;
        let most = workspace.limits().items;
        // Without an offset, from the first.
        let from = from.into_iter().sum::<usize>();
        let page = read.properties.iter().skip(from).take(most);
        let page: Vec<_> = page.map(property).collect();
        let next = from.saturating_add(page.len());
        let next = if next < read.properties.len() {
            count(next)
        } else {
            Json::Null
        };
        result.extend([
            ("node", text(&read.node)),
            ("from", read.from.as_deref().map_or(Json::Null, text)),
            ("properties_total", count(read.properties.len())),
            ("properties_next", next),
            ("properties", Json::List(page)),
        ]);
    }
    if let Some((from, to)) = asked {
        let making = admitted(workspace, Profile::Debug)?;
        let found = making.scene_route(&named.scene, (&from, &to), cancel);
        let found = found.map_err(|error| kept(workspace, &making, error))?;
        result.push(("route", way(&found)));
    }
    Ok(Compiled::of(Verb::InspectScene, false, result))
}

/// What `compose_scene` asks to be done.
struct Order {
    named: Named,
    expected: Revision,
    edits: Vec<SceneEdit>,
    apply: bool,
    /// The proposal the caller saw, which is the one it asks to be written.
    seen: Option<String>,
}

fn order(workspace: &Workspace, mut params: Params) -> Result<Order, Refusal> {
    let scene = params.text("scene")?;
    let expected = params.revision()?.ok_or_else(|| {
        let why = "The revision of the scene is missing: inspect_scene answers it";
        Refusal::new(Code::Malformed, why)
    })?;
    let edits = scene_edits::read(params.list("edits")?)?;
    given(workspace, &edits)?;
    let apply = params.flag("apply")? == Some(true);
    let confirm = params.flag("confirm")? == Some(true);
    let seen = params.optional_text("proposal")?;
    params.end()?;
    if apply {
        workspace.require(Permission::Edit)?;
        if seen.is_none() {
            let why = "apply takes the proposal that a preview answered";
            return Err(Refusal::new(Code::ConfirmationRequired, why));
        }
        let removes = |held: &SceneEdit| matches!(held, SceneEdit::Remove { .. });
        if !confirm && edits.iter().any(removes) {
            let why = "Removing a node takes it and what is under it away: say confirm";
            return Err(Refusal::new(Code::ConfirmationRequired, why));
        }
    }
    Ok(Order {
        named: named(workspace, scene)?,
        expected,
        edits,
        apply,
        seen,
    })
}

fn stale(path: &str) -> Refusal {
    let why = [path, " changed since the revision that was expected"].concat();
    Refusal::new(Code::StaleRevision, why)
}

/// `compose_scene`, from the revision `inspect_scene` answered.
pub(super) fn compose(workspace: &Workspace, params: Params) -> Result<Compiled, Refusal> {
    let order = order(workspace, params)?;
    let Named { scene, relative } = &order.named;
    // A scene that others installed, or that was generated, is left as it is.
    workspace.locate_for_writing(relative)?;
    going_on(workspace)?;
    if revised(workspace, relative)? != order.expected {
        return Err(stale(scene));
    }
    let making = admitted(workspace, Profile::Debug)?;
    if order.apply {
        let ready = making.ready();
        ready.map_err(|why| Refusal::new(Code::RecoveryRequired, why))?;
    }
    let cancel = &workspace.toolchain().cancel;
    let proposal = making.preview_scene(scene, &order.edits, cancel);
    let proposal = proposal.map_err(|error| kept(workspace, &making, error))?;
    going_on(workspace)?;
    let seen_as = Revision(Base::of(
        proposal
            .files
            .first()
            .map_or(&[][..], |file| file.before.as_slice()),
    ));
    if !proposal.files.is_empty() && seen_as != order.expected {
        return Err(stale(scene));
    }
    let mut result = Vec::from([("scene", text(scene))]);
    result.extend(proposed(&proposal, workspace.limits().items));
    let mut applied = false;
    if order.apply {
        if order.seen.as_deref() != Some(identity(&proposal).as_str()) {
            let why = "These edits no longer come to what was seen; look again";
            return Err(Refusal::new(Code::StaleRevision, why));
        }
        if !proposal.is_empty() {
            let mut history = workspace.history();
            let written = making.apply_scene(&mut history, &proposal, cancel);
            written.map_err(|why| failed(workspace, &making, why, Code::WriteFailed))?;
            applied = true;
        }
    }
    result.extend([
        ("applied", Json::Bool(applied)),
        ("revision", revised(workspace, relative)?.json()),
    ]);
    Ok(Compiled::of(Verb::ComposeScene, false, result))
}

/// `undo_scene`: take back the last scene edits of this session, or with `redo` make again
/// those taken back. It runs nothing: it writes back what the history holds, and only
/// while the project is trusted.
pub(super) fn undo(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let redo = params.flag("redo")? == Some(true);
    params.end()?;
    going_on(workspace)?;
    let making = admitted(workspace, Profile::Debug)?;
    // A write that was cut off is settled before the files are compared.
    let ready = making.ready();
    ready.map_err(|why| Refusal::new(Code::RecoveryRequired, why))?;
    let replayed = making.replay_scene(&mut workspace.history(), redo);
    let files = match replayed {
        Replayed::Done(files) => files,
        Replayed::Nothing => {
            let why = if redo {
                "This session took no change back"
            } else {
                "This session applied no change to take back"
            };
            return Err(Refusal::new(Code::NotFound, why));
        }
        Replayed::Changed(path) => return Err(stale(&["res://", &path].concat())),
        Replayed::Failed(why) => return Err(Refusal::new(Code::WriteFailed, why)),
    };
    let mut written = Vec::new();
    for path in &files {
        written.push(object([
            ("scene", text(&["res://", path].concat())),
            ("revision", revised(workspace, path)?.json()),
        ]));
    }
    let result = Vec::from([
        ("applied", Json::Bool(true)),
        ("scenes", Json::List(written)),
    ]);
    Ok(Compiled::of(Verb::UndoScene, false, result))
}
