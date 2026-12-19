//! Making a game with the engine's own exporter, and the proof that it holds
//! what was built.
//!
//! The engine ends well although the library is missing from the game, so its
//! word is not enough: what it wrote is looked at before it takes the place of
//! the game that was there.

use crate::environment::{Engine, Finding, Refusal, last_words, missing_template};
use crate::paths;
use crate::project::{Preset, presets};
use crate::run::{Failure, capture};
use crate::store::{Generation, Profile};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// How long the engine may take to import and package a project.
const LIMIT: Duration = Duration::from_secs(30 * 60);
/// The library of what runs in Godot's editor, which no game carries.
const TOOLS: &str = "frameworks_tools";
/// What the engine says of a library it has no file for.
const LACKING: &str = "library found for GDExtension";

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
                f.write_str(&path.to_string_lossy())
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

/// The preset of that name, which must be the only one.
fn chosen(order: &Order) -> Result<Preset, ExportError> {
    let mut named = presets(&order.project)?
        .into_iter()
        .filter(|preset| preset.name == order.preset);
    let found = named.next().ok_or_else(|| {
        let why = " has no Windows Desktop preset called ";
        refused(&[
            "The project",
            why,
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

/// The folder a game is made in, beside where it goes, removed with what is
/// left in it.
struct Staged(PathBuf);

impl Drop for Staged {
    fn drop(&mut self) {
        // What cannot be removed stays in a folder that says what it is.
        match fs::remove_dir_all(&self.0) {
            Ok(()) | Err(_) => {}
        }
    }
}

impl Staged {
    fn beside(output: &Path) -> Result<Self, ExportError> {
        let folder = output
            .parent()
            .ok_or_else(|| refused(&["Choose a file to export to"]))?;
        fs::create_dir_all(folder)?;
        let name = [".frameworks-export-", &std::process::id().to_string()].concat();
        let staged = folder.join(name);
        fs::create_dir(&staged)?;
        Ok(Self(staged))
    }
}

/// Whether the game in `folder` holds the library of `generation`, when there
/// is one, and no other of Frameworks.
fn check(
    folder: &Path,
    files: &[PathBuf],
    generation: Option<&Generation>,
) -> Result<(), ExportError> {
    let wanted = match generation {
        Some(generation) => Some((generation.library(), fs::read(generation.library())?)),
        None => None,
    };
    let mut held = 0;
    for file in files {
        let name = file
            .file_name()
            .map_or_else(Default::default, |name| name.to_string_lossy());
        if name.starts_with(TOOLS) {
            return Err(refused(&[
                "The game holds the library of the editor: ",
                &name,
            ]));
        }
        if let Some((library, bytes)) = &wanted
            && library.file_name() == file.file_name()
        {
            if fs::read(folder.join(file))? != *bytes {
                return Err(refused(&[
                    "The game holds another library than the one that was built",
                ]));
            }
            held += 1;
        }
    }
    if held == usize::from(generation.is_some()) {
        Ok(())
    } else {
        Err(refused(&[
            "The game does not hold the library that was built",
        ]))
    }
}

/// Put the files of `staged` in the place of those of the same name, or leave
/// every one that was there.
fn place(staged: &Path, files: &[PathBuf], target: &Path) -> io::Result<()> {
    let aside = staged.join(".previous");
    let mut moved: Vec<(&PathBuf, bool)> = Vec::new();
    let placed = files.iter().try_for_each(|file| {
        let to = target.join(file);
        for folder in [to.parent(), aside.join(file).parent()]
            .into_iter()
            .flatten()
        {
            fs::create_dir_all(folder)?;
        }
        let there = paths::present(&to)?;
        if there {
            fs::rename(&to, aside.join(file))?;
        }
        moved.push((file, there));
        fs::rename(staged.join(file), &to)
    });
    let Err(error) = placed else {
        return Ok(());
    };
    for (file, there) in moved.into_iter().rev() {
        let to = target.join(file);
        if paths::present(&to)? {
            fs::remove_file(&to)?;
        }
        if there {
            fs::rename(aside.join(file), &to)?;
        }
    }
    Err(error)
}

/// Export the project of `order` with the library of `generation`, which must
/// be the one installed in it for its profile. A project without documents has
/// none.
pub fn export(
    order: &Order,
    generation: Option<&Generation>,
    engine: &Path,
    cancel: &AtomicBool,
) -> Result<Receipt, ExportError> {
    let preset = chosen(order)?;
    if order
        .output
        .extension()
        .is_none_or(|held| !held.eq_ignore_ascii_case("exe"))
    {
        return Err(refused(&["The game is a program: its name ends in .exe"]));
    }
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
    let staged = Staged::beside(&order.output)?;
    let name = order
        .output
        .file_name()
        .ok_or_else(|| refused(&["Choose a file to export to"]))?;
    let mut command = Command::new(&engine.path);
    command.arg("--headless").arg("--path").arg(&order.project);
    command.arg(flag).arg(&preset.name).arg(staged.0.join(name));
    command.current_dir(&order.project);
    let answer = capture(command, cancel, LIMIT)?;
    let said = [answer.stdout.as_str(), &answer.stderr].concat();
    let mut files = Vec::new();
    listed(&staged.0, Path::new(""), &mut files)?;
    if !answer.success || !files.iter().any(|file| file.as_os_str() == name) {
        return Err(refused(&[
            "Godot could not export the project:\n",
            last_words(&said),
        ]));
    }
    if generation.is_some() && said.contains(LACKING) {
        return Err(refused(&[
            "Godot found no library for this game:\n",
            last_words(&said),
        ]));
    }
    check(&staged.0, &files, generation)?;
    let target = order
        .output
        .parent()
        .ok_or_else(|| refused(&["Choose a file to export to"]))?;
    place(&staged.0, &files, target)?;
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
