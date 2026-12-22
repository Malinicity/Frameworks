//! Exporting the game of the project: what is asked first, and what is said
//! when it ends.

use super::destined::project_file;
use super::project::Folder;
use super::release::{self, Making};
use super::{Level, Line, Msg, worker};
use crate::storage;
use crate::studio::files::Dialog;
use crate::studio::resource_tools::UNIMPORTED;
use crate::studio::run::project;
use crate::studio::trust::{self, SAFE_MODE};
use crate::studio::{DockTab, Message, Studio};
use builder::{Preset, Profile};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug)]
pub enum Event {
    Ask(Profile),
    /// Use this preset of the project.
    Preset(usize),
    Output(String),
    Start,
    Done(Result<String, String>),
}

/// What is asked before an export.
#[derive(Clone, Debug)]
pub struct Form {
    pub profile: Profile,
    pub presets: Vec<Preset>,
    pub chosen: usize,
    pub output: String,
    /// Whether there is a game at that place.
    pub replaces: bool,
    pub error: Option<&'static str>,
    project: PathBuf,
    /// The choices the form was asked under.
    epoch: u64,
}

const NO_PROJECT: &str = "Choose the folder of your project in File > Preferences first.";
const UNSAVED: &str =
    "An export is made from the files of the project. Save all its documents first.";
const NO_PRESET: &str =
    "The project has no Windows Desktop preset. Make one in Godot, in Project > Export.";
const NO_PROGRAM: &str = "Write where the game goes: a file that ends in .exe";
const CHANGED: &str = "The project or the preferences changed. Ask for the export again.";

impl Form {
    /// Where the game goes, from the project when only a part is said.
    fn target(&self) -> PathBuf {
        self.project
            .join(self.output.trim().trim_matches('"').trim())
    }

    fn set(&mut self, output: String) {
        self.output = output;
        self.error = None;
        self.replaces = self.target().is_file();
    }

    fn choose(&mut self, at: usize) {
        if let Some(preset) = self.presets.get(at) {
            self.chosen = at;
            let output = preset.output.clone();
            self.set(output);
        }
    }
}

fn presets(folder: &Folder) -> Result<Vec<Preset>, String> {
    builder::presets(folder.path()).map_err(|error| error.to_string())
}

impl Studio {
    pub(in crate::studio) fn export_message(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Ask(profile) => return self.ask_export(profile),
            Event::Start => return self.start_export(),
            Event::Preset(at) => {
                if let Some(Dialog::Export(form)) = &mut self.files.dialog {
                    form.choose(at);
                }
            }
            Event::Output(text) => {
                if let Some(Dialog::Export(form)) = &mut self.files.dialog {
                    form.set(text);
                }
            }
            Event::Done(answer) => {
                let cancel = self.build.exporting.take();
                let canceled = cancel.is_some_and(|held| held.load(Ordering::Acquire));
                self.dock = DockTab::Output;
                let (level, text) = match answer {
                    Ok(text) => {
                        self.status = "The game was exported · see Output";
                        (Level::Note, text)
                    }
                    // Cancelling is the author's own choice, and no error.
                    Err(text) if canceled => {
                        self.status = "Export canceled · the game was not exported";
                        (Level::Note, text)
                    }
                    Err(text) => {
                        self.status = "The game was not exported · see Output";
                        (Level::Error, text)
                    }
                };
                self.build.lines = text
                    .lines()
                    .map(|text| Line {
                        level,
                        text: text.to_owned(),
                        target: None,
                    })
                    .collect();
            }
        }
        Task::none()
    }

    fn refuse_export(&mut self, message: &'static str, path: &Path) -> Task<Message> {
        self.status = message;
        self.files.ask(Dialog::Notice {
            title: "Nothing was exported",
            message,
            path: storage::display(path),
        });
        Task::none()
    }

    fn ask_export(&mut self, profile: Profile) -> Task<Message> {
        if self.files.dialog.is_some() {
            return Task::none();
        }
        if self.build.building() {
            self.status = "A build is running · wait until it is done";
            return Task::none();
        }
        let Some(folder) = self.project_folder() else {
            return self.refuse_export(NO_PROJECT, Path::new(""));
        };
        if self.stranger().is_some() {
            return self.refuse_export(SAFE_MODE, folder.path());
        }
        let unsaved = |held: &&crate::studio::workspace::Document| {
            held.is_dirty() && held.path().is_some_and(|path| folder.admits(path))
        };
        if let Some(held) = self.workspace.documents().iter().find(unsaved) {
            let path = held.path().map(Path::to_path_buf);
            return self.refuse_export(UNSAVED, path.as_deref().map_or(folder.path(), |path| path));
        }
        let held = match presets(&folder) {
            Ok(held) if held.is_empty() => return self.refuse_export(NO_PRESET, folder.path()),
            Ok(held) => held,
            Err(why) => {
                drop(self.export_message(Event::Done(Err(why))));
                return Task::none();
            }
        };
        let mut form = Form {
            profile,
            presets: held,
            chosen: 0,
            output: String::new(),
            replaces: false,
            error: None,
            project: folder.path().to_path_buf(),
            epoch: self.build.epoch,
        };
        form.choose(0);
        self.files.ask(Dialog::Export(Box::new(form)));
        Task::none()
    }

    fn start_export(&mut self) -> Task<Message> {
        let Some(packaging) = self.admit_export() else {
            return Task::none();
        };
        worker::spawn(
            move || packaging.run(),
            |answer: Result<Result<String, String>, &'static str>| {
                let answer = answer.map_err(str::to_owned).and_then(|done| done);
                Message::Build(Msg::Export(Event::Done(answer)))
            },
        )
    }

    /// Take what the form asks for and the work it needs; `None` when there is
    /// no form or it says why not.
    fn admit_export(&mut self) -> Option<Packaging> {
        let unimported = self.import_pending();
        let state = self.build.store.as_deref().and_then(Path::parent);
        let state = state.map(Path::to_path_buf);
        let engine = project::engine(self.prefs.engine.as_deref());
        let warrant = self.admitted();
        let epoch = self.build.epoch;
        let Some(Dialog::Export(form)) = &mut self.files.dialog else {
            return None;
        };
        let Some(warrant) = warrant else {
            form.error = Some(SAFE_MODE);
            return None;
        };
        if form.epoch != epoch || !warrant.is_for(&form.project) {
            form.error = Some(CHANGED);
            return None;
        }
        let output = form.target();
        let program = output.extension();
        if unimported {
            form.error = Some(UNIMPORTED);
            return None;
        }
        if !program.is_some_and(|held| held.eq_ignore_ascii_case("exe")) {
            form.error = Some(NO_PROGRAM);
            return None;
        }
        let (engine, state) = match (engine, state) {
            (Ok(engine), Some(state)) => (engine, state),
            (Err(why), _) => {
                form.error = Some(why);
                return None;
            }
            (_, None) => {
                form.error = Some("There is no state folder to build in");
                return None;
            }
        };
        let preset = form
            .presets
            .get(form.chosen)
            .map(|held| held.name.clone())?;
        let making = Making {
            state,
            project: form.project.clone(),
            engine,
            profile: form.profile,
            // The dialog of the editor asks; an export never answers for it.
            accept_changes: false,
            warrant: Some(warrant),
        };
        let replace = form.replaces;
        self.files.dialog = None;
        self.status = "Exporting the game…";
        let cancel = Arc::new(AtomicBool::new(false));
        self.build.exporting = Some(Arc::clone(&cancel));
        Some(Packaging {
            making,
            preset,
            output,
            replace,
            cancel,
        })
    }
}

/// One export that was admitted, owned for its worker.
struct Packaging {
    making: Making,
    preset: String,
    output: PathBuf,
    replace: bool,
    cancel: Arc<AtomicBool>,
}

impl Packaging {
    /// What the worker does. The grant and the project file are asked again
    /// before anything of the project is touched.
    fn run(&self) -> Result<String, String> {
        trust::check(self.making.warrant.as_ref())?;
        project_file(&self.making.project)?;
        // Nothing is exported from a project whose files are not settled.
        crate::storage::resource_tools::settled(&self.making.state, &self.making.project)?;
        let order = (self.preset.as_str(), self.output.as_path(), self.replace);
        let (made, receipt) = self.making.export(order, &self.cancel)?;
        let mut lines = made.notes;
        lines.push(release::told(&receipt));
        Ok(lines.join("\n"))
    }
}

#[cfg(test)]
mod tests;
