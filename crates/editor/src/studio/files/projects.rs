//! Starting a game project and leaving it.

use super::{Action, After, Dialog, Purpose};
use crate::storage::{self, StoreError, resource_tools};
use crate::studio::build::Line;
use crate::studio::build::project::Folder;
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::settings::HELD;
use crate::studio::workspace::Document;
use crate::studio::{Message, Studio};
use builder::Level;
use iced::Task;
use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const SETTINGS: &str = "project.godot";

/// A project that is ready to be worked on.
#[derive(Clone, Debug)]
pub struct Ready {
    dir: PathBuf,
    /// Whether it has documents already.
    written: bool,
}

/// Use the engine project at `dir` as it is, or start one there. Nothing that
/// exists is written over.
fn begin(dir: &Path) -> Result<Ready, StoreError> {
    let failed = |error: std::io::Error| storage::classify(&error);
    match fs::create_dir(dir) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => return Err(failed(error)),
        _ => {}
    }
    let mut file = fs::OpenOptions::new();
    match file.write(true).create_new(true).open(dir.join(SETTINGS)) {
        Ok(mut file) => {
            let name = dir.file_name().map(|name| name.to_string_lossy());
            let name = name.as_deref().map_or("Game", |name| name);
            let text = [
                "config_version=5\n\n[application]\n\nconfig/name=\"",
                name,
                "\"\nconfig/features=PackedStringArray(\"4.8\")\n",
            ];
            file.write_all(text.concat().as_bytes()).map_err(failed)?;
        }
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(failed(error)),
    }
    let folder = Folder::of(dir).ok_or(StoreError::NotFound)?;
    let files = folder.files(&AtomicBool::new(false));
    Ok(Ready {
        dir: dir.to_path_buf(),
        written: !files.map_err(|_| StoreError::Io)?.is_empty(),
    })
}

impl Studio {
    pub(super) fn new_project(&mut self, dir: PathBuf) -> Task<Message> {
        let Some(Dialog::Browse(browser)) = &mut self.files.dialog else {
            return Task::none();
        };
        let generation = browser.wait();
        let lost = Action::Begun(generation, Err(StoreError::Interrupted));
        self.background(lost, move || Action::Begun(generation, begin(&dir)))
    }

    pub(super) fn project_begun(
        &mut self,
        generation: u64,
        result: Result<Ready, StoreError>,
    ) -> Task<Message> {
        let Some(Dialog::Browse(browser)) = &mut self.files.dialog else {
            return Task::none();
        };
        if !browser.awaits(generation) {
            return Task::none();
        }
        let ready = match result {
            Ok(ready) => ready,
            Err(error) => {
                browser.fail(error.message(), None);
                return Task::none();
            }
        };
        if self.resources.busy() {
            browser.fail(HELD, None);
            return Task::none();
        }
        self.files.folder.clone_from(&ready.dir);
        let settle = self.choose_project(Some(ready.dir));
        if ready.written {
            let open = self.browse(Purpose::Open);
            self.status = "Project chosen · open one of its documents";
            return Task::batch([settle, open]);
        }
        self.files.dialog = None;
        if let Err(error) = self.workspace.create() {
            self.status = error.message();
            return Task::none();
        }
        let shown = self.shown("Project ready");
        let class = self.declare(Act::Create(NewSymbol::Class));
        self.status = "Project ready · name its first class in the Inspector and save the document";
        Task::batch([settle, shown, class])
    }

    /// Settle, off the thread of the interface, a change of files that was cut in the project
    /// now chosen.
    pub(in crate::studio) fn settle_project(&mut self) -> Task<Message> {
        let store = self.build.store.as_deref().and_then(Path::parent);
        let (Some(folder), Some(state)) = (self.project_folder(), store) else {
            return Task::none();
        };
        let (state, project) = (state.to_path_buf(), folder.path().to_path_buf());
        let lost = String::from("The files of the project were not looked at");
        self.background(Action::Settled(Some(lost)), move || {
            Action::Settled(resource_tools::settled(&state, &project).err())
        })
    }

    pub(in crate::studio) fn project_settled(&mut self, why: Option<String>) {
        let Some(text) = why else {
            return;
        };
        self.status = "Recovery required · see Output";
        self.build.lines.push(Line {
            level: Level::Error,
            text,
            target: None,
        });
    }

    /// Close the documents of the project, asking about the unsaved ones, and
    /// then stop building and running in it.
    pub(in crate::studio) fn close_project(&mut self) -> Task<Message> {
        let Some(folder) = self.project_folder() else {
            self.status = "No project is open";
            return Task::none();
        };
        if self.resources.busy() {
            self.status = HELD;
            return Task::none();
        }
        let mut closing = Vec::new();
        loop {
            let mut open = self.workspace.documents().iter();
            let held = open.find(|held| held.path().is_some_and(|path| folder.holds(path)));
            let Some((key, dirty)) = held.map(|held| (held.key(), Document::is_dirty(held))) else {
                break;
            };
            if self.files.is_saving(key) {
                self.status = "Wait for the save to finish before closing";
                break;
            }
            if dirty {
                closing.push(self.bring_forward(key, "Unsaved changes"));
                let after = After::Project;
                self.files.dialog = Some(Dialog::Unsaved { key, after });
                return Task::batch(closing);
            }
            closing.push(self.remove_document(key));
            if self.workspace.get(key).is_some() {
                return Task::batch(closing);
            }
        }
        if self.prefs.project.is_none() {
            self.status = "The project is named by FRAMEWORKS_PROJECT · its documents were closed";
        } else {
            closing.push(self.choose_project(None));
            self.status = "Project closed";
        }
        Task::batch(closing)
    }
}
