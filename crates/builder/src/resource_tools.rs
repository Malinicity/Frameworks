//! Running a tool of a project and keeping what it proposes. The tool runs in a temporary project
//! with a copy of the scene it looks at, in a process of its own that ends with the answer. What
//! comes back is data: the files as they would be, the files that would move, and the rows that
//! say why. Nothing of the project changes until the author applies exactly what was shown.

mod moves;
mod scratch;

use crate::development::{self, Operation};
use crate::environment::{Engine, Private, last_words};
use crate::json::{self, Json};
use crate::paths;
use crate::run::{Failure, capture};
use crate::store::{Generation, StoreError};
use compiler::Fnv;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub use moves::{Row, expand, ready};

const FOLDER: &str = "tools";
const MARKER: &str = "FRAMEWORKS_TOOL_PASS";
const VERSION: i64 = 1;
const PATIENCE: Duration = Duration::from_secs(120);
/// What may be read back from the tool, before it is read.
const ANSWER: u64 = 4 << 20;
const FILE: u64 = 256 << 20;
const ROWS: usize = 512;
const TEXT: usize = 4096;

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
    /// The scene the tool looks at, as `res://…`, and the nodes chosen in it.
    pub scene: Option<(&'a str, &'a [Chosen])>,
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
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Proposal {
    pub title: String,
    pub sets: Vec<SetRow>,
    pub files: Vec<Replace>,
    pub moves: Vec<Row>,
}

impl Proposal {
    /// Whether the tool found nothing to change.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.moves.is_empty()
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
            held if held.is_control() => out.push(' '),
            held => out.push(held),
        }
    }
    out.push('"');
    out
}

fn asked(token: &str, request: &Request<'_>) -> String {
    let (scene, chosen) = request
        .scene
        .map_or_else(|| ("", &[][..]), |(scene, chosen)| (scene, chosen));
    let nodes: Vec<String> = chosen
        .iter()
        .map(|held| ["[", &quote(&held.node), ",", &quote(&held.class), "]"].concat())
        .collect();
    [
        "{\"version\":",
        &VERSION.to_string(),
        ",\"token\":",
        &quote(token),
        ",\"class\":",
        &quote(request.class),
        ",\"function\":",
        &quote(request.function),
        ",\"scene\":",
        &quote(scene),
        ",\"has_scene\":",
        if request.scene.is_some() {
            "true"
        } else {
            "false"
        },
        ",\"selection\":[",
        &nodes.join(","),
        "]}",
    ]
    .concat()
}

fn bounded(held: &Json, key: &str) -> Result<String, StoreError> {
    let text = held.get(key).and_then(Json::text);
    let text = text.ok_or(StoreError::Refused(
        "the answer of the tool is not well formed",
    ))?;
    if text.len() > TEXT {
        return Err(StoreError::Refused(
            "the answer of the tool has a text too long",
        ));
    }
    Ok(text.to_owned())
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
    let copied = match request.scene {
        Some((scene, _)) => scratch::scene(request.project, &scratch, scene)?,
        None => scratch::Copied::default(),
    };
    // A copy of the scene may not be laid over what the library or the engine put there.
    scratch::lay(request.project, &scratch, request.generation, cancel)?;
    let token = token()?;
    paths::new_file(
        &scratch.join("request.json"),
        asked(&token, request).as_bytes(),
    )?;
    let mut command = Command::new(&engine.path);
    command.current_dir(private.path());
    command.args(development::arguments(&scratch, Operation::Tool));
    let said = capture(command, cancel, PATIENCE).map_err(|error| match error {
        Failure::Cancelled => StoreError::from(Failure::Cancelled),
        Failure::Process(error) => StoreError::Io(error),
    })?;
    let complaint = said
        .stdout
        .lines()
        .chain(said.stderr.lines())
        .map(str::trim_start)
        .find(|line| {
            // A tool that fails is told by the library with a line of its own; the answer says why.
            let own = line.starts_with("ERROR: Frameworks fault ");
            !own && (line.starts_with("ERROR:") || line.starts_with("SCRIPT ERROR:"))
        });
    if let Some(line) = complaint {
        return Err(StoreError::Rejected(line.to_owned()));
    }
    if !said.success || !said.stdout.lines().any(|line| line.trim() == MARKER) {
        return Err(StoreError::Rejected(last_words(&said.stderr).to_owned()));
    }
    let bytes = paths::read(&scratch.join("response.json"), ANSWER)?;
    let bytes = bytes.ok_or(StoreError::Refused("the tool ended without an answer"))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| StoreError::Refused("the answer of the tool is not text"))?;
    let held = json::parse(&text).ok_or(StoreError::Refused(
        "the answer of the tool is not well formed",
    ))?;
    read_answer(&held, &token, request, &scratch, &copied.files, cancel)
}

fn read_answer(
    held: &Json,
    token: &str,
    request: &Request<'_>,
    scratch: &Path,
    allowed: &std::collections::BTreeSet<String>,
    cancel: &AtomicBool,
) -> Result<Proposal, StoreError> {
    if held.get("version").and_then(Json::whole) != Some(VERSION)
        || bounded(held, "token")? != token
    {
        return Err(StoreError::Refused("the answer is not for this question"));
    }
    if bounded(held, "status")? != "ok" {
        let why = bounded(held, "why")?;
        let site = held
            .get("site")
            .and_then(Json::whole)
            .map_or(-1, |held| held.max(-1));
        let said = if site >= 0 {
            [&why, " (site ", &site.to_string(), ")"].concat()
        } else {
            why
        };
        return Err(StoreError::Rejected(said));
    }
    let list = |key: &str| -> Result<&[Json], StoreError> {
        let rows = match held.get(key) {
            Some(held) => Json::list(held),
            None => &[],
        };
        if rows.len() > ROWS {
            return Err(StoreError::Refused(
                "the tool proposes more rows than are shown",
            ));
        }
        Ok(rows)
    };
    let mut sets = Vec::new();
    for row in list("sets")? {
        sets.push(SetRow {
            file: bounded(row, "file")?,
            node: bounded(row, "node")?,
            property: bounded(row, "property")?,
            before: bounded(row, "before")?,
            after: bounded(row, "after")?,
        });
    }
    let mut files = Vec::new();
    for name in list("files")? {
        let relative = scratch::relative(name.text().map_or("", |held| held))?;
        if !allowed.contains(&relative) {
            return Err(StoreError::Rejected(
                ["The tool changed a file it was not given: ", &relative].concat(),
            ));
        }
        let before = paths::read(&request.project.join(&relative), FILE)?.ok_or_else(|| {
            StoreError::Rejected(["The project has no file ", &relative].concat())
        })?;
        let after = paths::read(&scratch.join(&relative), FILE)?.ok_or(StoreError::Refused(
            "the tool did not leave a file it said it changed",
        ))?;
        let after = without_new_ids(&before, after);
        if before != after {
            files.push(Replace {
                path: relative,
                before,
                after,
            });
        }
    }
    let mut pairs = Vec::new();
    for row in list("moves")? {
        let [from, to] = row.list() else {
            return Err(StoreError::Refused(
                "the answer of the tool is not well formed",
            ));
        };
        pairs.push((
            from.text().map_or_else(String::new, str::to_owned),
            to.text().map_or_else(String::new, str::to_owned),
        ));
    }
    let moves = moves::expand(request.project, &pairs, cancel).map_err(StoreError::Rejected)?;
    let touched: Vec<&str> = files.iter().map(|held| held.path.as_str()).collect();
    if let Some(row) = moves
        .iter()
        .find(|row| touched.contains(&row.from.as_str()))
    {
        return Err(StoreError::Rejected(
            ["The plan sets and moves the same file: ", &row.from].concat(),
        ));
    }
    let title = request.function.replace('_', " ");
    let mut letters = title.chars();
    let title = letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    });
    Ok(Proposal {
        title,
        sets,
        files,
        moves,
    })
}

/// Saving a scene makes the engine number every node it did not number before, with a number it
/// draws anew each time. Numbers a scene did not have are left out of what is proposed: the
/// proposal holds what the tool changed, and is the same each time it is asked.
fn without_new_ids(before: &[u8], after: Vec<u8>) -> Vec<u8> {
    const MARK: &str = " unique_id=";
    if before
        .windows(MARK.len())
        .any(|window| window == MARK.as_bytes())
    {
        return after;
    }
    let Ok(text) = String::from_utf8(after.clone()) else {
        return after;
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find(MARK) {
        out.push_str(rest.get(..at).map_or("", |held| held));
        let digits = rest.get(at + MARK.len()..).map_or("", |held| held);
        let kept = digits.trim_start_matches(|held: char| held.is_ascii_digit());
        rest = kept;
    }
    out.push_str(rest);
    out.into_bytes()
}
