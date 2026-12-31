//! Running a tool of a project and keeping what it proposes. The tool runs in a temporary project
//! with a copy of the scene it looks at, in a process of its own that ends with the answer. What
//! comes back is data: the files as they would be, the files that would move, and the rows that
//! say why. Nothing of the project changes until the author applies exactly what was shown.

mod answer;
mod arguments;
mod compose;
mod containers;
mod moves;
mod others;
pub(crate) mod scratch;
mod uids;

use crate::development::{self, Operation};
use crate::environment::{Engine, Private, last_words};
use crate::json;
use crate::paths;
use crate::run::{BUILD, Failure, PROGRESS, capture_heard};
use crate::store::{Generation, StoreError};
use compiler::Fnv;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub use answer::ReportRow;
pub use arguments::{Argument, BadArgument};
pub use compose::{
    Call, Calls, Clip, Collision, ComposeError, Composition, Inspection, Looping, Property,
    PropertyValue, RagdollBone, Refusal, Route, SceneEdit, Track, ValueKind, Waypoint, compose,
    inspect, route,
};
pub use moves::{
    Doomed, Kept, Referencer, Removal, Row, Unused, Used, asset_removal, expand, ready,
    remove_assets, unused_assets,
};
pub use others::installed_by_others;

const FOLDER: &str = "tools";
const MARKER: &str = "FRAMEWORKS_TOOL_PASS";
const VERSION: i64 = 1;
const PATIENCE: Duration = Duration::from_secs(120);
/// What may be read back from the tool, before it is read.
const ANSWER: u64 = 4 << 20;
/// A node the author chose, by its place in the scene and the class it was seen to be.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Chosen {
    /// Relative to the root of the scene: `.` for the root.
    pub node: String,
    pub class: String,
}

/// What to run, and what to run it on.
pub struct Request<'a> {
    /// Where Frameworks keeps its state.
    pub root: &'a Path,
    pub engine: Option<&'a Path>,
    pub project: &'a Path,
    pub generation: &'a Generation,
    pub class: &'a str,
    pub function: &'a str,
    /// What the function takes, in its order.
    pub arguments: &'a [Argument],
    /// The scene the tool looks at, as `res://…`, and the nodes chosen in it.
    pub scene: Option<(&'a str, &'a [Chosen])>,
    /// The files the tool names, which it may read.
    pub loads: &'a [String],
    /// Whether the library of the tools links the cores, and so the game's is not loaded beside it.
    pub cores: bool,
}

/// A property the tool would set, as it is shown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SetRow {
    pub file: String,
    pub node: String,
    pub property: String,
    pub before: String,
    pub after: String,
}

/// A file that would hold other bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Replace {
    pub path: String,
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}

/// What a tool proposes, whole: applying it is doing exactly this.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Proposal {
    pub title: String,
    pub sets: Vec<SetRow>,
    pub files: Vec<Replace>,
    pub moves: Vec<Row>,
    /// What the tool says about the project, in its order. It changes nothing.
    pub reports: Vec<ReportRow>,
    /// What the tool was given of the project: applying asks that it still is so.
    inputs: scratch::Inventory,
}

impl Proposal {
    /// Whether the tool found nothing to change.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.moves.is_empty()
    }

    /// Whether everything the tool read of `project` still is as it was, whether or not the
    /// proposal writes it; or what is not.
    pub fn unchanged(&self, project: &Path) -> Result<(), String> {
        self.inputs.unchanged(project, &AtomicBool::new(false))
    }
}

fn token() -> Result<String, StoreError> {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(std::io::Error::other)?;
    let mut sum = Fnv::new();
    sum.feed(&since.as_nanos().to_le_bytes());
    sum.feed(&std::process::id().to_le_bytes());
    Ok(sum.finish().to_string())
}

fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for held in text.chars() {
        match held {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            held if held.is_control() => out.push(' '),
            held => out.push(held),
        }
    }
    out.push('"');
    out
}

fn asked(token: &str, request: &Request<'_>, models: &str) -> String {
    let (scene, chosen) = request
        .scene
        .map_or_else(|| ("", &[][..]), |(scene, chosen)| (scene, chosen));
    let nodes: Vec<String> = chosen
        .iter()
        .map(|held| ["[", &quote(&held.node), ",", &quote(&held.class), "]"].concat())
        .collect();
    let arguments: Vec<String> = request.arguments.iter().map(Argument::said).collect();
    [
        "{\"version\":",
        &VERSION.to_string(),
        ",\"token\":",
        &quote(token),
        ",\"class\":",
        &quote(request.class),
        ",\"function\":",
        &quote(request.function),
        ",\"arguments\":[",
        &arguments.join(","),
        "],\"scene\":",
        &quote(scene),
        ",\"has_scene\":",
        if request.scene.is_some() {
            "true"
        } else {
            "false"
        },
        ",\"selection\":[",
        &nodes.join(","),
        "],\"containers\":[",
        models,
        "]}",
    ]
    .concat()
}

/// Why a tool proposes nothing.
#[derive(Debug, Eq, PartialEq)]
pub enum ToolError {
    Cancelled,
    Failed(String),
}

impl std::fmt::Display for ToolError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => out.write_str("The tool was stopped"),
            Self::Failed(why) => out.write_str(why),
        }
    }
}

impl std::error::Error for ToolError {}

impl From<StoreError> for ToolError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Cargo(Failure::Cancelled) => Self::Cancelled,
            StoreError::Rejected(why) => Self::Failed(why),
            other => Self::Failed(other.to_string()),
        }
    }
}

/// Run `request` and read what it proposes, or why it proposes nothing.
pub fn preview(request: &Request<'_>, cancel: &AtomicBool) -> Result<Proposal, ToolError> {
    Ok(run(request, cancel)?)
}

fn run(request: &Request<'_>, cancel: &AtomicBool) -> Result<Proposal, StoreError> {
    crate::legacy::admit(request.project, cancel).map_err(StoreError::Rejected)?;
    let engine = Engine::capture(request.engine, cancel)?;
    let folder = request.root.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let private = Private::new(&folder)?;
    let scratch = private.path().join("project");
    fs::create_dir(&scratch)?;
    let mut inputs = match request.scene {
        Some((scene, _)) => scratch::scene(request.project, &scratch, scene)?,
        None => scratch::Inventory::default(),
    };
    let loads = needed(request)?;
    scratch::loads(request.project, &scratch, &mut inputs, &loads)?;
    // A copy of the scene may not be laid over what the library or the engine put there.
    scratch::lay(
        request.project,
        &scratch,
        (request.generation, request.cores),
        &mut inputs,
        cancel,
    )?;
    let token = token()?;
    let models = containers::asked(request.project, cancel)?;
    paths::new_file(
        &scratch.join("request.json"),
        asked(&token, request, &models).as_bytes(),
    )?;
    let held = answered(&engine, private.path(), &scratch, cancel)?;
    let asked = (request.project, request.function);
    answer::read(&held, &token, asked, &scratch, inputs, cancel)
}

/// The files the run is given: those the tools name and those chosen for this one, which must
/// be there.
fn needed(request: &Request<'_>) -> Result<Vec<String>, StoreError> {
    let mut loads = request.loads.to_vec();
    for argument in request.arguments {
        if let Argument::Asset { path, .. } = argument {
            let relative = scratch::relative(path)?;
            if !paths::present(&request.project.join(relative))? {
                return Err(StoreError::Rejected(
                    [path, " is not in the project"].concat(),
                ));
            }
            loads.push(path.clone());
        }
    }
    Ok(loads)
}

/// The first thing the engine complained of on one of its streams, with the step told
/// before it. A shader's own line says what is wrong and the line after it where; both
/// come before the bare `ERROR:` that follows them.
fn complaint(stream: &str) -> Option<String> {
    let mut step = None;
    let mut lines = stream.lines().map(str::trim_start);
    while let Some(line) = lines.next() {
        if let Some(told) = line.strip_prefix(PROGRESS) {
            step = Some(told);
            continue;
        }
        let shader = line.starts_with("SHADER ERROR:");
        // A tool that fails is told by the library with a line of its own; the answer says why.
        let own = line.starts_with("ERROR: Frameworks fault ");
        let engine = line.starts_with("ERROR:") || line.starts_with("SCRIPT ERROR:");
        if !shader && (own || !engine) {
            continue;
        }
        let mut said = line.to_owned();
        // `at: (null) (:3)`: the number ends the line.
        let number = shader
            .then(|| lines.next())
            .flatten()
            .filter(|at| at.starts_with("at:"))
            .and_then(|at| at.trim_end_matches(')').rsplit(':').next())
            .and_then(|at| at.parse::<u32>().ok());
        if let Some(number) = number {
            said = [&said, " (line ", &number.to_string(), " of the shader)"].concat();
        }
        if let Some(step) = step {
            said = [&said, " during ", step].concat();
        }
        return Some(said);
    }
    None
}

/// The size of the files under `folder`; what cannot be read counts for nothing.
fn bytes_under(folder: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| match entry.metadata() {
            Ok(held) if held.is_dir() => bytes_under(&entry.path()),
            Ok(held) => held.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Start the engine on the temporary project laid out in `scratch` and read what it answered.
fn answered(
    engine: &Engine,
    folder: &Path,
    scratch: &Path,
    cancel: &AtomicBool,
) -> Result<json::Json, StoreError> {
    let mut command = Command::new(&engine.path);
    command.current_dir(folder);
    command.args(development::arguments(scratch, Operation::Tool));
    // A step the engine cannot tell the progress of, loading or saving, grows with
    // what was copied for it: each megabyte allows one more second of silence.
    let quiet = PATIENCE + Duration::from_secs(bytes_under(scratch) >> 20);
    let said = capture_heard(command, cancel, quiet, BUILD).map_err(|error| match error {
        Failure::Cancelled => StoreError::from(Failure::Cancelled),
        Failure::Process(error) => StoreError::Io(error),
    })?;
    if let Some(complaint) = complaint(&said.stdout).or_else(|| complaint(&said.stderr)) {
        return Err(StoreError::Rejected(complaint));
    }
    if !said.success || !said.stdout.lines().any(|line| line.trim() == MARKER) {
        return Err(StoreError::Rejected(last_words(&said.stderr).to_owned()));
    }
    let bytes = paths::read(&scratch.join("response.json"), ANSWER)?;
    let bytes = bytes.ok_or(StoreError::Refused("the tool ended without an answer"))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| StoreError::Refused("the answer of the tool is not text"))?;
    json::parse(&text).ok_or(StoreError::Refused(
        "the answer of the tool is not well formed",
    ))
}
