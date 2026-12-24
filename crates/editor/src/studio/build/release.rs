//! A project built from its files and put where it runs, in one go. The export
//! of the menu and the commands without a window are the same work.

use super::compile::Asked;
use super::project::{Closed, Folder};
use super::publish::{Assets, Library, Outcome};
use super::worker::{Finished, Installation, Native, Work};
use super::{Line, summary};
use crate::studio::reference;
use crate::studio::run::project::{self, Game};
use crate::studio::trust::{self, Warrant};
use builder::{CommitGate, ExportError, Generation, Order, Profile, Project, Receipt, Store};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// What is built, with what and how.
#[derive(Clone, Debug)]
pub(crate) struct Making {
    /// Where the editor keeps its own files.
    pub state: PathBuf,
    pub project: PathBuf,
    pub engine: PathBuf,
    pub profile: Profile,
    /// Whether the changes the scenes need for a new library are made: the
    /// answer of their author, given before being asked.
    pub accept_changes: bool,
    /// What is asked again before each step that runs the project: the grant
    /// of the session or the stored one. None only when `--trust` admits the
    /// one invocation it was passed to.
    pub warrant: Option<Warrant>,
}

/// What became of it.
pub(crate) struct Made {
    /// None when the project has no documents.
    pub generation: Option<Generation>,
    /// What there is to know about a library that was made.
    pub notes: Vec<String>,
    /// The library as installed, held while the game is made from it.
    installed: Option<Arc<Library>>,
    folder: Folder,
    /// The documents of the folder as they were built.
    closed: Vec<Closed>,
}

const NO_PROJECT: &str = "Name the folder of a Godot project";
const LEFT: &str = "The project has no documents, and still has a library made of some. Delete its frameworks_generated folder to export the game without it.";
const CHANGED: &str = "A document of the project changed while it was building. Try again.";
const SUPERSEDED: &str =
    "The project changed while the game was being made, so nothing was replaced. Try again.";
pub(crate) const SCENES_BROKEN: &str = "Scenes of the project use something this library changes. Build the project in the editor, which shows what would change and asks, or pass --accept-changes to make those changes. They are:";
const UNSEEN: &str = "Some files that may use what this library changes could not be read, so nothing is changed. Fix them and build again. These are:";

fn said(lines: Vec<Line>) -> String {
    let counted = summary(&lines);
    let told = lines.into_iter().map(|line| line.text).chain(counted);
    told.collect::<Vec<_>>().join("\n")
}

impl Making {
    pub(crate) fn built(
        &self,
        folder: &Folder,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Finished, String> {
        let store = self.state.join("build");
        let work = Work {
            token: 0,
            asked: Asked {
                root: 0,
                open: Vec::new(),
                reference: reference::offered(&store, &self.engine, folder, cancel),
                folder: Some(folder.clone()),
                whole: true,
            },
            native: Some(Native {
                root: store,
                profile: self.profile,
                engine: self.engine.clone(),
            }),
            warrant: self.warrant.clone(),
            // Built from the files of the project, whatever a window shows.
            destined: None,
            cancel: Arc::clone(cancel),
        };
        Ok(work.run())
    }

    /// Build the project and put the library in it. Nothing is asked: what
    /// needs an answer is refused.
    pub fn run(&self, cancel: &Arc<AtomicBool>) -> Result<Made, String> {
        self.run_while(&|| Ok(()), cancel)
    }

    /// The same, installing nothing unless `still` holds for what was built.
    fn run_while(
        &self,
        still: &dyn Fn() -> Result<(), String>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Made, String> {
        let named = Some(self.project.as_os_str().to_owned());
        let Game::Own(game) = project::game_of(named, PathBuf::new())? else {
            return Err(String::from(NO_PROJECT));
        };
        let folder = Folder::of(game.dir()).ok_or("The folder of the project cannot be read")?;
        // A grant is of a place: the name may lead elsewhere by now.
        let admitted = self.warrant.as_ref();
        if admitted.is_some_and(|warrant| !warrant.is_for(folder.path())) {
            return Err(String::from(trust::SAFE_MODE));
        }
        if folder.files(cancel)?.is_empty() {
            if folder.path().join("frameworks_generated").exists() {
                return Err(String::from(LEFT));
            }
            let store = self.state.join("build");
            builder::check_manifests(&store, folder.path(), cancel)
                .map_err(|error| error.to_string())?;
            return Ok(Made {
                generation: None,
                notes: vec![String::from("The project has no documents")],
                installed: None,
                folder,
                closed: Vec::new(),
            });
        }
        let finished = self.built(&folder, cancel)?;
        let Some((generated, candidate)) = finished.generated.zip(finished.candidate) else {
            return Err(if finished.canceled {
                String::from("Canceled")
            } else {
                said(finished.lines)
            });
        };
        still()?;
        if !folder.unchanged(&[], &finished.closed, cancel)? {
            return Err(String::from(CHANGED));
        }
        // Activating loads the library in the engine.
        trust::check(self.warrant.as_ref())?;
        Store::open(&self.state.join("build"))
            .map(|store| store.with_engine(self.engine.clone()))
            .and_then(|store| {
                store.activate_checked(&candidate.generation, cancel, &CommitGate::default())
            })
            .map_err(|error| error.to_string())?;
        let mut installation = Installation {
            token: 0,
            game: Game::Own(game),
            generation: candidate.generation.clone(),
            generated,
            state: self.state.clone(),
            allowed: None,
            assets: Assets::default(),
            warrant: self.warrant.clone(),
        };
        let mut outcome = installation.run()?;
        let mut changed = Vec::new();
        // Allowed as they were found: what moves in between is asked again.
        if let Outcome::Asks(made) = &outcome
            && self.accept_changes
            && !made.blocked()
        {
            changed.extend(made.uses.iter().map(|held| {
                [
                    "Changed: ",
                    &held.file,
                    " · ",
                    &held.place,
                    " · ",
                    &held.held,
                ]
                .concat()
            }));
            installation.allowed = Some(Arc::clone(made));
            outcome = installation.run()?;
        }
        match outcome {
            Outcome::Ready(library, more) => {
                let counted = summary(&finished.lines);
                let mut notes: Vec<_> = finished.lines.into_iter().map(|line| line.text).collect();
                notes.extend(counted);
                notes.extend(changed);
                notes.extend(more);
                Ok(Made {
                    generation: Some(candidate.generation),
                    notes,
                    installed: Some(library),
                    folder,
                    closed: finished.closed,
                })
            }
            Outcome::Asks(made) => {
                let why = if made.blocked() {
                    UNSEEN
                } else {
                    SCENES_BROKEN
                };
                let mut text = String::from(why);
                for held in &made.uses {
                    text.extend(["\n", &held.file, " · ", &held.place, " · ", &held.held]);
                }
                let others = [("Named in ", &made.mentions), ("Not read: ", &made.unread)];
                for (title, held) in others {
                    for line in held {
                        text.extend(["\n", title, line]);
                    }
                }
                Err(text)
            }
        }
    }

    /// Build it, install it and package the game.
    pub(crate) fn export(
        &self,
        (preset, output, replace): (&str, &Path, bool),
        still: &dyn Fn() -> Result<(), String>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<(Made, Receipt), String> {
        // What the game is made of besides the documents, as it is now.
        let settings = Settings::of(&self.project)?;
        let mut made = self.run_while(still, cancel)?;
        let order = Order {
            project: self.project.clone(),
            profile: self.profile,
            preset: String::from(preset),
            output: output.to_path_buf(),
            replace,
        };
        let still = |placed: bool| made.unchanged(&settings, placed, cancel);
        let generation = made.generation.as_ref();
        trust::check(self.warrant.as_ref())?;
        let receipt = builder::export_checked(&order, generation, &self.engine, cancel, &still);
        let receipt = receipt.map_err(|error| error.to_string())?;
        // The project is not kept locked past the game it was made into.
        made.installed = None;
        Ok((made, receipt))
    }
}

/// The files of a project that say how its game is made.
#[derive(Eq, PartialEq)]
struct Settings {
    /// Read again at the same place: what names a project counts too.
    dir: PathBuf,
    project: Project,
    presets: Vec<u8>,
}

impl Settings {
    fn of(dir: &Path) -> Result<Self, String> {
        let read =
            |error: std::io::Error| ["Cannot read the project: ", &error.to_string()].concat();
        let project = Project::capture(dir).map_err(read)?;
        let presets = match std::fs::read(dir.join("export_presets.cfg")) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(read(error)),
        };
        Ok(Self {
            dir: dir.to_path_buf(),
            project,
            presets,
        })
    }
}

impl Made {
    /// Whether the game is still made from what was built. With the files in
    /// place (`placed`) a cancellation comes too late to count.
    fn unchanged(
        &self,
        settings: &Settings,
        placed: bool,
        cancel: &AtomicBool,
    ) -> Result<(), ExportError> {
        if !placed && cancel.load(Ordering::Acquire) {
            return Err(ExportError::Cancelled);
        }
        if let Some(library) = &self.installed {
            library.installed.check()?;
        }
        let never = AtomicBool::new(false);
        let cancel = if placed { &never } else { cancel };
        let documents = match &self.generation {
            Some(_) => self.folder.unchanged(&[], &self.closed, cancel),
            None => (self.folder.files(cancel)).map(|held| {
                held.is_empty() && !self.folder.path().join("frameworks_generated").exists()
            }),
        };
        let now = Settings::of(&settings.dir).map_err(ExportError::Refused)?;
        if documents.map_err(ExportError::Refused)? && now == *settings {
            Ok(())
        } else {
            Err(ExportError::Refused(String::from(SUPERSEDED)))
        }
    }
}

/// What to say of a game that was exported.
pub(crate) fn told(receipt: &Receipt) -> String {
    let profile = match receipt.profile {
        Profile::Debug => "debug",
        Profile::Release => "release",
    };
    let held = match receipt.generation {
        Some(number) => [
            "it holds the library that was built, generation ",
            &number.to_string(),
            ", and no other",
        ]
        .concat(),
        None => String::from("it holds no library of Frameworks"),
    };
    [
        "Exported \"",
        &receipt.preset,
        "\" (",
        profile,
        ") to ",
        &crate::storage::display(&receipt.output),
        " · ",
        &receipt.files.join(", "),
        " · ",
        &held,
    ]
    .concat()
}

#[cfg(test)]
mod tests;
