//! Making a game with the engine's own exporter, and the proof that it holds
//! what was built.
//!
//! The engine ends well although the library is missing from the game, so its
//! word is not enough: what it wrote is looked at before it takes the place of
//! the game that was there.

mod authoring;
mod declared;
mod place;
mod shipped;
#[cfg(test)]
mod tests;

use crate::environment::{Engine, Finding, Refusal, last_words, missing_template};
use crate::paths;
use crate::platform::{
    DEVELOPMENT_PREFIX, ENGINE_FEATURES, GAME_PREFIX, LIBRARY_SUFFIX, PRESET_PLATFORM,
    PROGRAM_EXTENSION, TOOLS_PREFIX, is_program,
};
use crate::project::{Preset, presets, project_files};
use crate::run::{Failure, capture};
use crate::store::{Generation, Profile};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use place::Staged;

/// How long the engine may take to import and package a project.
const LIMIT: Duration = Duration::from_secs(30 * 60);
/// Where an earlier editor bridge lived in a project.
const BRIDGE: &str = "addons/frameworks_bridge";
/// Every library Frameworks builds for a game starts with this.
const LIBRARY: &str = GAME_PREFIX;

/// What to export and where to.
#[derive(Clone, Debug)]
pub struct Order {
    pub project: PathBuf,
    pub profile: Profile,
    /// The name the project gives the preset.
    pub preset: String,
    /// The program to write. What it needs is written beside it.
    pub output: PathBuf,
    /// Whether a game that is already there may be replaced.
    pub replace: bool,
}

/// What was exported and what was checked of it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub profile: Profile,
    pub preset: String,
    /// None when the project has no documents.
    pub generation: Option<u64>,
    pub output: PathBuf,
    /// The names of the files of the game.
    pub files: Vec<String>,
}

#[derive(Debug)]
pub enum ExportError {
    Cancelled,
    /// The machine or the project lacks something.
    Lacks(Vec<Finding>),
    /// There is a game at that place already.
    Present(PathBuf),
    Refused(String),
    Io(io::Error),
}

impl From<io::Error> for ExportError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<Failure> for ExportError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Cancelled => Self::Cancelled,
            Failure::Process(error) => Self::Io(error),
        }
    }
}

impl From<Refusal> for ExportError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Lacks(found) => Self::Lacks(found),
            Refusal::Failed(failure) => failure.into(),
        }
    }
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => f.write_str("The export was canceled"),
            Self::Lacks(found) => {
                for (at, finding) in found.iter().enumerate() {
                    f.write_str(if at == 0 { "" } else { "; " })?;
                    f.write_str(&finding.detail)?;
                }
                Ok(())
            }
            Self::Present(path) => {
                f.write_str("There is a file already at ")?;
                f.write_str(&place::named(path))
            }
            Self::Refused(why) => f.write_str(why),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ExportError {}

fn refused(parts: &[&str]) -> ExportError {
    ExportError::Refused(parts.concat())
}

/// Whether `name` is the library of `prefix` or is named for it, as its
/// descriptor is.
fn named_for(name: &str, prefix: &str) -> bool {
    let held = name.trim_start_matches("lib");
    held.starts_with(prefix.trim_start_matches("lib"))
}

/// Refuse a project that holds what only development runs, which the exporter
/// would pack. The files stay where they are, for their author to remove.
fn product_only(project: &Path, cancel: &AtomicBool) -> Result<(), ExportError> {
    let mut held = Vec::new();
    if paths::present(&project.join(BRIDGE))? {
        held.push(["res://", BRIDGE].concat());
    }
    for path in project_files(project, &["gdextension"], cancel)? {
        let name = path.file_name().and_then(|name| name.to_str());
        if name.is_some_and(|name| named_for(name, DEVELOPMENT_PREFIX)) {
            let inside = path.strip_prefix(project).map_err(io::Error::other)?;
            held.push(["res://", &inside.to_string_lossy()].concat());
        }
    }
    if held.is_empty() {
        return Ok(());
    }
    Err(refused(&[
        "The project holds what only development runs. Remove it before exporting: ",
        &held.join(", "),
    ]))
}

/// Whether the engine said it has no file for a declared library. It says so in
/// the language of the editor, so the line is told by what no translation
/// changes: the descriptor it names and the features it lists.
fn lacking(said: &str) -> bool {
    let [_, feature] = ENGINE_FEATURES;
    said.lines()
        .any(|line| line.contains(".gdextension\"") && line.contains(feature))
}

/// The engine ends well although a declared library is missing from the game,
/// whether that library was generated or written by hand.
fn complete(said: &str) -> Result<(), ExportError> {
    if lacking(said) {
        return Err(refused(&[
            "Godot found no library for this game:\n",
            last_words(said),
        ]));
    }
    Ok(())
}

/// The preset of that name, which must be the only one.
fn chosen(order: &Order) -> Result<Preset, ExportError> {
    let mut named = presets(&order.project)?
        .into_iter()
        .filter(|preset| preset.name == order.preset);
    let found = named.next().ok_or_else(|| {
        refused(&[
            "The project has no ",
            PRESET_PLATFORM,
            " preset called ",
            &order.preset,
            ". Make it in Godot, in Project > Export.",
        ])
    })?;
    if named.next().is_some() {
        return Err(refused(&[
            "The project has two presets called ",
            &order.preset,
        ]));
    }
    authoring::admit(&order.project, &found)?;
    Ok(found)
}

/// Every file under `folder`, by its path from it.
fn listed(folder: &Path, inside: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder.join(inside))? {
        let entry = entry?;
        let path = inside.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            listed(folder, &path, found)?;
        } else {
            found.push(path);
        }
    }
    found.sort_unstable();
    Ok(())
}

/// Whether the game in `folder` holds the library of `generation`, when there
/// is one, no other of Frameworks, nothing of the editor or of authoring and
/// each of `own`. That library must run on the machine of a player.
fn check(
    folder: &Path,
    files: &[PathBuf],
    generation: Option<&Generation>,
    own: &[declared::Declared],
) -> Result<(), ExportError> {
    declared::held(folder, files, own)?;
    let wanted = match generation {
        Some(held) => Some((held.library(), fs::read(held.library())?, held.profile())),
        None => None,
    };
    let mut held = 0_usize;
    for file in files {
        paths::plain(file)?;
        paths::ordinary(&folder.join(file), false)?;
        let name = file.file_name().and_then(|name| name.to_str());
        let name = name.ok_or_else(|| refused(&["The game has a file without a readable name"]))?;
        let lower = name.to_ascii_lowercase();
        if named_for(name, TOOLS_PREFIX) || named_for(name, DEVELOPMENT_PREFIX) {
            return Err(refused(&["The game holds a library of the editor: ", name]));
        }
        if authoring::authored(&lower) {
            return Err(refused(&["The game holds an authoring file: ", name]));
        }
        if !(name.ends_with(LIBRARY_SUFFIX) && name.starts_with(LIBRARY)) {
            continue;
        }
        let Some((library, bytes, profile)) = &wanted else {
            return Err(refused(&[
                "The game must have no Frameworks library: ",
                name,
            ]));
        };
        let expected = library.file_name().and_then(|name| name.to_str());
        if expected != Some(name) || fs::read(folder.join(file))? != *bytes {
            return Err(refused(&[
                "The game holds another library than the one that was built: ",
                name,
            ]));
        }
        shipped::admit(bytes, *profile)?;
        held += 1;
    }
    if held == usize::from(generation.is_some()) {
        Ok(())
    } else {
        Err(refused(&[
            "The game does not hold the library that was built",
        ]))
    }
}

/// Put what was staged in the place of the game, only when it holds; it is
/// looked at again once it is there.
fn deliver(
    staged: &mut Staged,
    target: &Path,
    to: (&OsStr, bool),
    files: &[PathBuf],
    (generation, own): (Option<&Generation>, &[declared::Declared]),
    still: &dyn Fn(bool) -> Result<(), ExportError>,
) -> Result<(), ExportError> {
    check(&staged.path, files, generation, own)?;
    let confirm = |placed: bool| {
        if placed {
            check(target, files, generation, own)?;
        }
        still(placed)
    };
    place::publish(staged, target, to, files, &confirm, &|_| Ok(()))
}

/// Export the project of `order` with the library of `generation`, which must
/// be the one installed in it for its profile. A project without documents has
/// none.
///
/// It asks `still` whether what the game is made from is as it was:
/// before the engine starts and before the first file is replaced, with `false`,
/// and once more with all in place, with `true`. A refusal then puts back what
/// was there; it must not be a cancellation, which is past by then.
pub fn export_checked(
    order: &Order,
    generation: Option<&Generation>,
    engine: &Path,
    cancel: &AtomicBool,
    still: &dyn Fn(bool) -> Result<(), ExportError>,
) -> Result<Receipt, ExportError> {
    let preset = chosen(order)?;
    crate::legacy::admit(&order.project, cancel).map_err(ExportError::Refused)?;
    product_only(&order.project, cancel)?;
    if !is_program(&order.output) {
        return Err(refused(&[
            "The game is a program: its name ends in .",
            PROGRAM_EXTENSION,
        ]));
    }
    let target = order.output.parent();
    let name = order.output.file_name();
    let (target, name) = target
        .zip(name)
        .ok_or_else(|| refused(&["Choose a file to export to"]))?;
    // An export into that folder that was cut off is put back first.
    place::recover(target)?;
    if !order.replace && paths::present(&order.output)? {
        return Err(ExportError::Present(order.output.clone()));
    }
    let profile = order.profile;
    let engine = Engine::capture(Some(engine), cancel)?;
    let [debug, release] = &preset.templates;
    let (template, flag) = match profile {
        Profile::Debug => (debug, "--export-debug"),
        Profile::Release => (release, "--export-release"),
    };
    if let Some(lack) = missing_template(&engine, profile, template) {
        return Err(ExportError::Lacks(vec![lack]));
    }
    // A game without documents is proven by the libraries the project declares.
    let own = match generation {
        Some(_) => Vec::new(),
        None => declared::libraries(&order.project, profile, cancel)?,
    };
    still(false)?;
    let mut staged = Staged::beside(target)?;
    let mut command = Command::new(&engine.path);
    command.arg("--headless").arg("--path").arg(&order.project);
    command
        .arg(flag)
        .arg(&preset.name)
        .arg(staged.path.join(name));
    command.current_dir(&order.project);
    let answer = capture(command, cancel, LIMIT)?;
    let said = [answer.stdout.as_str(), &answer.stderr].concat();
    // The console wrapper Godot adds to a Linux export is a shell script, which
    // no game of Frameworks carries.
    let wrapper = staged.path.join(name).with_extension("sh");
    if paths::present(&wrapper)? {
        paths::remove_file(&wrapper)?;
    }
    if generation.is_some() {
        shipped::notices(&staged.path, name)?;
    }
    let mut files = Vec::new();
    listed(&staged.path, Path::new(""), &mut files)?;
    if !answer.success || !files.iter().any(|file| file.as_os_str() == name) {
        // A crash says nothing on its streams: the exit code is what tells it.
        let code = answer
            .code
            .map_or_else(|| String::from("unknown"), |code| code.to_string());
        return Err(refused(&[
            "Godot could not export the project (exit code ",
            &code,
            "):\n",
            last_words(&said),
        ]));
    }
    complete(&said)?;
    let asked = |placed: bool| {
        if !placed && cancel.load(Ordering::Acquire) {
            return Err(ExportError::Cancelled);
        }
        still(placed)
    };
    let to = (name, order.replace);
    let proof = (generation, own.as_slice());
    deliver(&mut staged, target, to, &files, proof, &asked)?;
    Ok(Receipt {
        profile,
        preset: preset.name,
        generation: generation.map(Generation::number),
        output: order.output.clone(),
        files: files
            .iter()
            .map(|file| file.to_string_lossy().into_owned())
            .collect(),
    })
}
