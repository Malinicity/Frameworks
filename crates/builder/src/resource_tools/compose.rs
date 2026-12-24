//! Composing a scene of a project: the engine edits a copy and what comes back is a
//! [`Proposal`], shown, applied and undone like that of any tool.

mod edit;

pub use edit::{Refusal, SceneEdit};

use super::answer::{bounded, list, proposed, set_row};
use super::{Proposal, Replace, SetRow, ToolError, VERSION, answered, quote, scratch, token};
use crate::environment::{Engine, Private};
use crate::json::Json;
use crate::paths;
use crate::project::Scenes;
use crate::store::StoreError;
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

const FILE: u64 = 256 << 20;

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

/// The scene's name inside the project, when it is one of text.
fn text_scene(scene: &str) -> Result<String, Refusal> {
    scratch::relative(scene)
        .ok()
        .filter(|held| held.ends_with(".tscn"))
        .ok_or_else(|| Refusal::NotAScene {
            scene: scene.to_owned(),
        })
}

/// What can be told of the edits before the engine is started.
fn admit(request: &Composition<'_>, scenes: &Scenes) -> Result<(), Refusal> {
    for held in request.edits {
        if let Some(node) = held.unwritable() {
            return Err(Refusal::NotFinite {
                node: node.to_owned(),
            });
        }
        if let SceneEdit::Instance { scene, .. } = held {
            // The engine would answer a missing file with an error of its own.
            let there =
                scratch::relative(scene).is_ok_and(|held| request.project.join(held).is_file());
            let scene = scene.clone();
            if !there {
                return Err(Refusal::NotAScene { scene });
            }
            if scenes.made_of(&scene, request.scene) {
                return Err(Refusal::Recursive { scene });
            }
        }
    }
    Ok(())
}

fn asked(token: &str, request: &Composition<'_>) -> String {
    let edits: Vec<String> = request.edits.iter().map(SceneEdit::written).collect();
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

fn refusal(held: &Json) -> Result<Refusal, StoreError> {
    let said = |key: &str| bounded(held, key);
    Ok(match said("code")?.as_str() {
        "root" => Refusal::Root,
        "missing" => Refusal::Missing {
            node: said("node")?,
        },
        "instanced" => Refusal::Instanced {
            node: said("node")?,
        },
        "inherited" => Refusal::Inherited {
            node: said("node")?,
        },
        "bad_name" => Refusal::BadName {
            name: said("name")?,
        },
        "name_taken" => Refusal::NameTaken {
            name: said("name")?,
        },
        "cycle" => Refusal::Cycle {
            node: said("node")?,
        },
        "unknown_class" => Refusal::UnknownClass {
            class: said("class")?,
        },
        "not_a_scene" => Refusal::NotAScene {
            scene: said("scene")?,
        },
        "recursive" => Refusal::Recursive {
            scene: said("scene")?,
        },
        "index" => Refusal::Index {
            index: said("index")?
                .parse()
                .map_err(|_| StoreError::Refused("the answer is not well formed"))?,
        },
        "wrong_kind" => Refusal::WrongKind {
            node: said("node")?,
        },
        "referenced" => Refusal::Referenced {
            by: said("by")?,
            property: said("property")?,
            path: said("path")?,
        },
        "connected" => Refusal::Connected {
            node: said("node")?,
            other: said("other")?,
        },
        _ => return Err(StoreError::Refused("the answer is not well formed")),
    })
}

/// Ask the engine to make `request.edits` on a copy of the scene, and give what would change.
/// The project's installed game library is loaded, so that its classes can be used.
pub fn compose(request: &Composition<'_>, cancel: &AtomicBool) -> Result<Proposal, ComposeError> {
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
        .filter_map(|held| match held {
            SceneEdit::Instance { scene, .. } => Some(scene.clone()),
            _ => None,
        })
        .collect();
    scratch::loads(request.project, &copy, &mut inputs, &parts)?;
    scratch::lay_scene(request.project, &copy, &mut inputs, cancel)?;
    let token = token()?;
    paths::new_file(
        &copy.join("request.json"),
        asked(&token, request).as_bytes(),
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
        "refused" => return Err(refusal(&held)?.into()),
        _ => return Err(ComposeError::Failed(bounded(&held, "why")?)),
    }
    for claimed in request.edits.iter().flat_map(SceneEdit::claims) {
        if let Some(file) = scenes.named_elsewhere(request.scene, &claimed) {
            return Err(Refusal::NamedElsewhere { file }.into());
        }
    }
    // The scenes that were looked through for names must still say the same when applied.
    for other in scenes.holding(request.scene) {
        inputs.note(request.project, &scratch::relative(&other)?)?;
    }
    let sets: Vec<SetRow> = list(&held, "sets")?
        .iter()
        .map(set_row)
        .collect::<Result<_, _>>()?;
    let before = inputs
        .editable(&relative)
        .ok_or(StoreError::Refused("the scene was not read"))?;
    let after = paths::read(&copy.join(&relative), FILE)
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
