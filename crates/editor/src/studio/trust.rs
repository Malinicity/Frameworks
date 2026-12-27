//! Consent to run what a project of the user holds. Opening, reading and
//! searching run nothing. Building into it, running it, asking the engine for
//! its scripts and using its tools do. One decision is made for each place a
//! project is at, and again when it moves; a session without it is in Safe Mode.

use super::build::project::{Folder, same_file};
use super::files::Action;
use super::{Message, Studio, welcome};
use crate::storage::{Expect, StoreError, Warning, preferences};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(test)]
mod tests;

/// More projects than this are not remembered; the oldest is asked again.
const REMEMBERED: usize = 64;
const CHANGED: &str =
    "Preferences changed on disk and were not written · reload them in File > Preferences";
/// What every refusal of a session without the grant says, and what its bar reads.
pub(in crate::studio) const SAFE_MODE: &str = "Safe Mode · Native execution is disabled";
pub(in crate::studio) const NOT_SAVED: &str =
    "Project opened in Safe Mode. Trust could not be saved.";
const TRUSTED: &str = "Project trusted · native execution is enabled";
/// What the one decision says, above the full root of the project.
pub(in crate::studio) const WARNING: &str = "Trust and open this project? Building or running it can execute Rust build scripts, procedural macros and native libraries from this folder. Only trust projects whose source you know.";

/// What is decided, or already known, about the project being entered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::studio) enum Consent {
    /// Allowed before, as a worker read it.
    Granted,
    /// Allowed now by an explicit action: it counts once written and read back.
    Trust,
    /// Safe Mode.
    Safe,
}

/// Whether `file` keeps the project in `root` as one that may run. A grant is
/// of a place: it authenticates no revision under version control and does not
/// notice other content put there.
pub(in crate::studio) fn kept(file: Option<&Path>, root: &Path) -> bool {
    let Some(folder) = Folder::of(root) else {
        return false;
    };
    let held = file.map(preferences::read);
    held.is_some_and(|held| held.trusted.iter().any(|place| folder.is_at(place)))
}

/// The warrant of work without a window, when `file` keeps the project in
/// `folder` as one that may run. It is of the folder found now, and is asked
/// again before every step that runs code of it.
pub(crate) fn granted(file: Option<PathBuf>, folder: &Path) -> Option<Warrant> {
    let root = Folder::of(folder)?.path().to_path_buf();
    kept(file.as_deref(), &root).then(|| Warrant {
        file,
        root,
        withheld: Arc::default(),
    })
}

/// What a worker asks again, right before a step that runs code of a project,
/// of the root and the session it was sent for.
#[derive(Clone, Debug)]
pub(crate) struct Warrant {
    file: Option<PathBuf>,
    root: PathBuf,
    /// The restriction of that session, which a failed check sets.
    withheld: Arc<AtomicBool>,
}

impl Warrant {
    /// Refuse when the session or the stored grant no longer allows the root.
    pub(in crate::studio) fn check(&self) -> Result<(), String> {
        if !self.withheld.load(Ordering::Acquire) && kept(self.file.as_deref(), &self.root) {
            return Ok(());
        }
        self.withheld.store(true, Ordering::Release);
        Err(String::from(SAFE_MODE))
    }

    /// Whether this is about the project at `root`.
    pub(crate) fn is_for(&self, root: &Path) -> bool {
        Folder::of(root).is_some_and(|folder| folder.is_at(&self.root))
    }
}

/// Check `warrant`, when the work involves a project at all.
pub(in crate::studio) fn check(warrant: Option<&Warrant>) -> Result<(), String> {
    warrant.map_or(Ok(()), Warrant::check)
}

impl Studio {
    /// The project in use, when it may not run: its author has not allowed it,
    /// or this session is in Safe Mode.
    pub(super) fn stranger(&self) -> Option<PathBuf> {
        let folder = self.project_folder()?;
        let known = self.prefs.trusted.iter().any(|held| folder.is_at(held));
        let withheld = self.withheld.load(Ordering::Acquire);
        (!known || withheld).then(|| folder.path().to_path_buf())
    }

    /// The root the Safe Mode bar names. It reads no disk, for the view.
    pub(super) fn safe_root(&self) -> Option<&Path> {
        let root = self.project_path()?;
        let known = self.prefs.trusted.iter();
        let known = { known }.any(|held| same_file(held, root));
        let withheld = self.withheld.load(Ordering::Acquire);
        (!known || withheld).then_some(root)
    }

    /// What the workers of the project in use ask again.
    pub(super) fn warrant(&self) -> Option<Warrant> {
        let folder = self.project_folder()?;
        Some(Warrant {
            file: self.preferences.clone(),
            root: folder.path().to_path_buf(),
            withheld: Arc::clone(&self.withheld),
        })
    }

    /// The warrant of a session that may run now; none in Safe Mode.
    pub(super) fn admitted(&self) -> Option<Warrant> {
        self.stranger().is_none().then(|| self.warrant()).flatten()
    }

    /// Start a session of access, with or without the grant. It is a flag of its
    /// own, so that no worker or answer of an earlier one changes it.
    pub(super) fn withhold(&mut self, withheld: bool) {
        self.withheld = Arc::new(AtomicBool::new(withheld));
        self.intake.stop();
    }

    /// Write that the project at `project`, the one whose opening was confirmed,
    /// may run. A failure leaves the list as it was.
    pub(super) fn remember_trust(&mut self, project: &Path) -> Result<(), StoreError> {
        let folder = Folder::of(project).ok_or(StoreError::NotFound)?;
        let active = self.project_folder();
        if !active.is_some_and(|held| held.is_at(folder.path())) {
            return Err(StoreError::Moved);
        }
        if self.preferences.is_none() {
            return Err(StoreError::NotFound);
        }
        let trusted = &mut self.prefs.trusted;
        let known = trusted.iter().any(|held| folder.is_at(held));
        let evicted = (!known && trusted.len() >= REMEMBERED).then(|| trusted.remove(0));
        if !known {
            trusted.push(folder.path().to_path_buf());
        }
        // Written even when known: the file must still hold what is believed.
        match self.write_preferences() {
            Ok(warning) => {
                if let Some(warning) = warning {
                    self.status = warning.message();
                }
                Ok(())
            }
            Err((error, _)) => {
                if !known {
                    self.prefs.trusted.pop();
                }
                if let Some(oldest) = evicted {
                    self.prefs.trusted.insert(0, oldest);
                }
                Err(error)
            }
        }
    }

    /// Allow the project in use, as Trust and Open, Trust Project and a trusted
    /// publication do. Safe Mode lasts until a worker has read the grant back.
    pub(super) fn grant_trust(&mut self) -> Task<Message> {
        let Some(root) = self.project_path().map(Path::to_path_buf) else {
            return Task::none();
        };
        self.withhold(true);
        let written = self.remember_trust(&root);
        let (Ok(()), Some(warrant)) = (written, self.warrant()) else {
            self.status = NOT_SAVED;
            return Task::none();
        };
        let session = Arc::clone(&self.withheld);
        let lost = welcome::Msg::Confirmed(Arc::clone(&session), false);
        self.background(Action::Hub(lost), move || {
            let held = kept(warrant.file.as_deref(), &warrant.root);
            Action::Hub(welcome::Msg::Confirmed(session, held))
        })
    }

    /// The grant of the session `session` was read back, or was not there.
    pub(super) fn trust_confirmed(&mut self, session: &Arc<AtomicBool>, held: bool) {
        if !Arc::ptr_eq(session, &self.withheld) {
            return;
        }
        if held {
            self.withhold(false);
            self.status = TRUSTED;
        } else {
            self.status = NOT_SAVED;
        }
    }

    /// The project in use may run, as after Trust Project, for tests of what
    /// comes after consent.
    #[cfg(test)]
    pub(super) fn allow_project(&mut self) -> Result<(), &'static str> {
        let root = self.project_folder().ok_or("no project is in use")?;
        if self.preferences.is_none() {
            let folder = crate::storage::tests::Scratch::named("grant")
                .map_err(|_| "no folder for the grant")?;
            self.preferences = Some(folder.file("preferences.txt"));
            self.preferences_expected = Ok(Expect::Absent);
            self.scratch.push(folder);
        }
        self.remember_trust(root.path())
            .map_err(StoreError::message)?;
        self.withhold(false);
        Ok(())
    }

    /// Keep the choices for the next start. A failure loses only them.
    pub(super) fn store_preferences(&mut self) {
        match self.save_preferences() {
            Ok(None) => {}
            Ok(Some(warning)) => self.status = warning.message(),
            Err(why) => self.status = why,
        }
    }

    /// Keep the choices, or say why they were not kept. A file that another
    /// editor changed is left as it is, and nothing is written over it until
    /// the preferences are reloaded.
    pub(super) fn save_preferences(&mut self) -> Result<Option<Warning>, &'static str> {
        self.write_preferences().map_err(|(_, why)| why)
    }

    fn write_preferences(&mut self) -> Result<Option<Warning>, (StoreError, &'static str)> {
        let Some(file) = &self.preferences else {
            return Ok(None);
        };
        let expect = self.preferences_expected;
        let expect = expect.map_err(|why| (StoreError::Changed, why))?;
        match preferences::write(file, &self.prefs, expect) {
            Ok(published) => {
                self.preferences_expected = Ok(Expect::Matches(published.base));
                Ok(published.warning)
            }
            Err(error @ (StoreError::Changed | StoreError::Exists)) => {
                self.preferences_expected = Err(CHANGED);
                Err((error, CHANGED))
            }
            Err(error) => Err((error, error.message())),
        }
    }
}
