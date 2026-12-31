//! Composing a scene of a project: the engine edits a copy and what comes back is a
//! [`Proposal`], shown, applied and undone like that of any tool.

mod edit;
mod inspect;
mod keys;
mod refusal;
mod route;
#[cfg(test)]
mod tests;
mod value;

pub(super) use edit::claimed;
pub use edit::{Collision, RagdollBone, SceneEdit};
pub use inspect::{Inspection, Property, ValueKind, inspect};
pub use keys::{Call, Calls, Clip, Looping, Track};
pub use refusal::Refusal;
pub use route::{Route, Waypoint, route};
pub use value::PropertyValue;

use super::answer::{bounded, list, proposed, set_row};
use super::{
    Proposal, Replace, SetRow, ToolError, VERSION, answered, others, quote, scratch, token,
};
use crate::environment::{Engine, Private};
use crate::json::Json;
use crate::paths;
use crate::project::{LARGEST_SCENE, Scenes, unimported};
use crate::spelling::spelled_as_on_disk;
use crate::store::{BUILDS, Generation, Store, StoreError};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// The scene to compose and the edits, made in order. They are applied and undone together.
pub struct Composition<'a> {
    /// Where Frameworks keeps its state.
    pub root: &'a Path,
    pub engine: Option<&'a Path>,
    pub project: &'a Path,
    /// A scene of text, as `res://….tscn`.
    pub scene: &'a str,
    pub edits: &'a [SceneEdit],
}

/// Why a scene is left as it is.
#[derive(Debug, Eq, PartialEq)]
pub enum ComposeError {
    Cancelled,
    Refused(Refusal),
    Failed(String),
}

impl std::fmt::Display for ComposeError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => out.write_str("The edit was stopped"),
            Self::Refused(why) => why.fmt(out),
            Self::Failed(why) => out.write_str(why),
        }
    }
}

impl std::error::Error for ComposeError {}

impl From<Refusal> for ComposeError {
    fn from(why: Refusal) -> Self {
        Self::Refused(why)
    }
}

impl From<StoreError> for ComposeError {
    fn from(error: StoreError) -> Self {
        match ToolError::from(error) {
            ToolError::Cancelled => Self::Cancelled,
            ToolError::Failed(why) => Self::Failed(why),
        }
    }
}

/// What the engine refused to change of a node, in the words of the refusal.
pub(super) fn refused(held: &Json) -> StoreError {
    match refusal::answered(held) {
        Ok(why) => StoreError::Rejected(why.to_string()),
        Err(error) => error,
    }
}

/// Refuse a change that would take a node from where another scene names it, or put one where
/// another does. The scenes that were looked through must still say the same when applied.
pub(super) fn unnamed_elsewhere(
    project: &Path,
    (scenes, scene): (&Scenes, &str),
    claimed: impl Iterator<Item = String>,
    inputs: &mut scratch::Inventory,
) -> Result<(), ComposeError> {
    for held in claimed {
        if let Some(file) = scenes.named_elsewhere(scene, &held) {
            return Err(Refusal::NamedElsewhere { file }.into());
        }
    }
    for other in scenes.holding(scene) {
        inputs.note(project, &scratch::relative(&other)?)?;
    }
    Ok(())
}

/// The scene's name inside the project, when it is one of text.
fn text_scene(scene: &str) -> Result<String, Refusal> {
    scratch::relative(scene)
        .ok()
        .filter(|held| held.ends_with(".tscn"))
        .ok_or_else(|| Refusal::NotAScene {
            scene: scene.to_owned(),
        })
}

/// The resources an edit gives a property.
fn given(edit: &SceneEdit) -> &[String] {
    match edit {
        SceneEdit::Set {
            value: PropertyValue::Resource(path),
            ..
        } => std::slice::from_ref(path),
        SceneEdit::Set {
            value: PropertyValue::Resources(paths),
            ..
        } => paths,
        _ => &[],
    }
}

/// Whether what an edit gives names what the scene holds, `node:property`, and no file: a
/// file says its scheme.
fn placed(path: &str) -> bool {
    !path.contains("://") && path.contains(':')
}

/// Whether what an edit gives names a file of the disk, by its whole path: a picture or a font
/// that the scene then holds itself. A node's name cannot hold what parts a drive.
fn on_disk(path: &str) -> bool {
    !path.contains("://") && Path::new(path).is_absolute()
}

/// The files of the disk a scene can hold what is in, as the engine reads them by itself.
const HELD: [&str; 13] = [
    "png", "jpg", "jpeg", "webp", "svg", "bmp", "tga", "hdr", "exr", "ttf", "otf", "woff", "woff2",
];

/// What can be told of the scene and the edits before the engine is started.
fn admit(request: &Composition<'_>, scenes: &Scenes) -> Result<(), Refusal> {
    let spelled = |held: &str| spelled_as_on_disk(request.project, held);
    // A scene that is not there is left for reading it to find missing.
    if !scratch::relative(request.scene).is_ok_and(|held| spelled(&held)) {
        let scene = request.scene.to_owned();
        return Err(Refusal::NotAScene { scene });
    }
    // The engine would answer a missing file with an error of its own.
    let there = |path: &str| {
        scratch::relative(path)
            .is_ok_and(|held| request.project.join(&held).is_file() && spelled(&held))
    };
    // Nor would it load what it has yet to import.
    let imported = |path: &str| match scratch::relative(path) {
        Ok(held) if unimported(request.project, &held) => Err(Refusal::NotImported {
            path: path.to_owned(),
        }),
        _ => Ok(()),
    };
    for held in request.edits {
        if let Some(node) = held.unwritable() {
            return Err(Refusal::NotFinite {
                node: node.to_owned(),
            });
        }
        for path in given(held).iter().filter(|path| on_disk(path)) {
            let ending = Path::new(path).extension().and_then(|held| held.to_str());
            let taken = ending
                .is_some_and(|ending| HELD.iter().any(|held| held.eq_ignore_ascii_case(ending)));
            if !taken || !Path::new(path).is_file() {
                return Err(Refusal::NotEmbeddable {
                    path: path.to_owned(),
                });
            }
        }
        // What the scene holds is for the engine to find.
        for path in given(held)
            .iter()
            .filter(|path| !placed(path) && !on_disk(path))
        {
            if !there(path) {
                return Err(Refusal::NotAResource {
                    path: path.to_owned(),
                });
            }
            imported(path)?;
            if scenes.made_of(path, request.scene) {
                return Err(Refusal::Recursive {
                    scene: path.to_owned(),
                });
            }
        }
        if let SceneEdit::Instance { scene, .. } = held {
            let scene = scene.clone();
            if !there(&scene) {
                return Err(Refusal::NotAScene { scene });
            }
            imported(&scene)?;
            if scenes.made_of(&scene, request.scene) {
                return Err(Refusal::Recursive { scene });
            }
        }
    }
    Ok(())
}

/// The question. `after` is one more item for the engine, after the edits.
fn asked(token: &str, request: &Composition<'_>, after: Option<&str>) -> String {
    let mut edits: Vec<String> = request.edits.iter().map(SceneEdit::written).collect();
    edits.extend(after.map(str::to_owned));
    [
        "{\"version\":",
        &VERSION.to_string(),
        ",\"token\":",
        &quote(token),
        ",\"composed\":",
        &quote(request.scene),
        ",\"edits\":[",
        &edits.join(","),
        "]}",
    ]
    .concat()
}

/// What the engine answered and the copy it worked on.
struct Done {
    held: Json,
    inputs: scratch::Inventory,
    scenes: Scenes,
    /// The scene inside the project.
    relative: String,
    copy: PathBuf,
    /// The copy is thrown away with this.
    _private: Private,
}

/// The library of the game that was built last, published or not.
fn last_built(request: &Composition<'_>) -> Result<Option<Generation>, StoreError> {
    let store = request.root.join(BUILDS);
    if !store.is_dir() {
        return Ok(None);
    }
    Ok(Store::open(&store)?.built_for(request.project))
}

/// Lay out a copy of the scene and what the edits name, and have the engine make them.
/// The library of the game that was built last is loaded, or without one the installed one,
/// so that its classes can be used.
fn run(
    request: &Composition<'_>,
    after: Option<&str>,
    cancel: &AtomicBool,
) -> Result<Done, ComposeError> {
    crate::legacy::admit(request.project, cancel).map_err(ComposeError::Failed)?;
    let relative = text_scene(request.scene)?;
    let scenes = Scenes::read(request.project, cancel).map_err(StoreError::from)?;
    admit(request, &scenes)?;
    let engine = Engine::capture(request.engine, cancel).map_err(StoreError::from)?;
    let folder = request.root.join(super::FOLDER);
    fs::create_dir_all(&folder).map_err(StoreError::from)?;
    let private = Private::new(&folder).map_err(StoreError::from)?;
    let copy = private.path().join("project");
    fs::create_dir(&copy).map_err(StoreError::from)?;
    let mut inputs = scratch::scene(request.project, &copy, request.scene)?;
    let parts: Vec<String> = request
        .edits
        .iter()
        .flat_map(|held| match held {
            SceneEdit::Instance { scene, .. } => std::slice::from_ref(scene),
            other => given(other),
        })
        .cloned()
        .collect();
    scratch::loads(request.project, &copy, &mut inputs, &parts)?;
    let built = last_built(request)?;
    scratch::lay_scene(request.project, &copy, &mut inputs, built.as_ref(), cancel)?;
    let token = token()?;
    paths::new_file(
        &copy.join("request.json"),
        asked(&token, request, after).as_bytes(),
    )
    .map_err(StoreError::from)?;
    let held = answered(&engine, private.path(), &copy, cancel)?;
    if held.get("version").and_then(Json::whole) != Some(VERSION)
        || bounded(&held, "token")? != token
    {
        return Err(StoreError::Refused("the answer is not for this question").into());
    }
    match bounded(&held, "status")?.as_str() {
        "ok" => {}
        "refused" => return Err(refusal::answered(&held)?.into()),
        _ => return Err(ComposeError::Failed(bounded(&held, "why")?)),
    }
    Ok(Done {
        held,
        inputs,
        scenes,
        relative,
        copy,
        _private: private,
    })
}

/// Ask the engine to make `request.edits` on a copy of the scene, and give what would change.
pub fn compose(request: &Composition<'_>, cancel: &AtomicBool) -> Result<Proposal, ComposeError> {
    // A scene that others installed can be looked at, and is left as it is.
    let changed = text_scene(request.scene)?;
    others::untouched(request.project, &changed).map_err(ComposeError::Failed)?;
    let Done {
        held,
        mut inputs,
        scenes,
        relative,
        copy,
        _private,
    } = run(request, None, cancel)?;
    let claimed = request.edits.iter().flat_map(SceneEdit::claims);
    let scene = (&scenes, request.scene);
    unnamed_elsewhere(request.project, scene, claimed, &mut inputs)?;
    let sets: Vec<SetRow> = list(&held, "sets")?
        .iter()
        .map(set_row)
        .collect::<Result<_, _>>()?;
    let before = inputs
        .editable(&relative)
        .ok_or(StoreError::Refused("the scene was not read"))?;
    let after = paths::read(&copy.join(&relative), LARGEST_SCENE)
        .map_err(StoreError::from)?
        .ok_or(StoreError::Refused("the scene was not saved"))?;
    let after = proposed(request.project, before, after);
    let mut files = Vec::new();
    if !sets.is_empty() && before != after {
        files.push(Replace {
            before: before.to_vec(),
            path: relative.clone(),
            after,
        });
    }
    inputs
        .unchanged(request.project, cancel)
        .map_err(ComposeError::Failed)?;
    Ok(Proposal {
        title: ["Compose ", &relative].concat(),
        sets,
        files,
        moves: Vec::new(),
        reports: Vec::new(),
        inputs,
    })
}
