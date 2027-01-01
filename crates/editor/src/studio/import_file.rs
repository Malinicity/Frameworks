//! File > Import File…: a media file from anywhere on the disk is brought into
//! the project and imported, as Import New Asset in Unity and Import in Unreal.
//! A video is only brought in: the engine plays its file.
//! It does what `import_file` does.

use super::build::spawn;
use super::files::{Dialog, Purpose};
use super::run::project::engine;
use super::trust::{self, Warrant};
use super::{Message, Studio};
use crate::storage::Base;
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[cfg(test)]
mod tests;

/// The file chosen and where in the project it is to be.
#[derive(Debug)]
pub struct Form {
    project: PathBuf,
    pub source: PathBuf,
    pub destination: String,
    /// The file the destination held when it was last looked at: the next
    /// Import replaces that one and no other.
    pub replacing: Option<Base>,
    pub running: bool,
    pub note: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Imported,
    /// The destination holds this, and replacing it was not agreed to.
    Holds(Base),
}

#[derive(Clone, Debug)]
pub enum Msg {
    Destination(String),
    Import,
    /// How the import into a project ended.
    Done(PathBuf, Result<Outcome, String>),
}

impl Form {
    fn chosen(project: &Path, source: &Path) -> Self {
        let name = source.file_name().map(|held| held.to_string_lossy());
        Self {
            project: project.to_path_buf(),
            source: source.to_path_buf(),
            destination: ["res://", name.as_deref().map_or("", |name| name)].concat(),
            replacing: None,
            running: false,
            note: None,
        }
    }

    fn name(&mut self, destination: String) {
        self.destination = destination;
        (self.replacing, self.note) = (None, None);
    }

    fn ended(&mut self, done: Result<Outcome, String>) {
        self.running = false;
        self.replacing = None;
        self.note = Some(match done {
            Ok(Outcome::Imported) => "Imported".to_owned(),
            Ok(Outcome::Holds(held)) => {
                self.replacing = Some(held);
                [&self.destination, " is there · Replace replaces it"].concat()
            }
            Err(why) => why,
        });
    }
}

/// Bring `source` to `destination` of the project and have the engine import it.
/// A file that is there is replaced only when it is the one `agreed` names.
fn bring_in(
    warrant: Option<&Warrant>,
    (state, engine, project): (&Path, &Path, &Path),
    (source, destination): (&Path, &str),
    agreed: Option<Base>,
) -> Result<Outcome, String> {
    let _turn = super::run::importing();
    crate::storage::resource_tools::settled(state, project)?;
    let said = |error: std::io::Error| error.to_string();
    let arrival = builder::arrival(project, source, destination).map_err(said)?;
    let held = arrival.held().map(Base::of);
    if let Some(held) = held.filter(|held| agreed != Some(*held)) {
        return Ok(Outcome::Holds(held));
    }
    trust::check(warrant)?;
    builder::bring(engine, &arrival, &AtomicBool::new(false)).map_err(said)?;
    Ok(Outcome::Imported)
}

impl Studio {
    /// Choose the file on disk to import into the open project.
    pub(in crate::studio) fn choose_import(&mut self) -> Task<Message> {
        if self.project_folder().is_none() {
            self.status = "Open a project first";
            return Task::none();
        }
        self.browse(Purpose::ImportFile)
    }

    /// The file is chosen: where it goes is asked next.
    pub(in crate::studio) fn import_chosen(&mut self, source: &Path) {
        let folder = self.project_folder();
        self.files.dialog =
            folder.map(|folder| Dialog::ImportFile(Box::new(Form::chosen(folder.path(), source))));
    }

    fn import_file_form(&mut self) -> Option<&mut Form> {
        match &mut self.files.dialog {
            Some(Dialog::ImportFile(form)) => Some(form),
            _ => None,
        }
    }

    pub(in crate::studio) fn import_file_message(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Destination(typed) => {
                if let Some(form) = self.import_file_form().filter(|form| !form.running) {
                    form.name(typed);
                }
            }
            Msg::Import => return self.start_import(),
            Msg::Done(project, done) => {
                let imported = done == Ok(Outcome::Imported);
                if imported {
                    self.note_import(&project, true);
                }
                if let Some(form) = self.import_file_form()
                    && form.project == project
                {
                    form.ended(done);
                }
                if imported {
                    // The lists of the project hold the new file.
                    return self.take_in();
                }
            }
        }
        Task::none()
    }

    fn start_import(&mut self) -> Task<Message> {
        let blocked = self.composition_blocked().is_some();
        let busy = blocked || self.run.active() || self.build.building();
        let engine = engine(self.prefs.engine.as_deref()).ok();
        let state = self.state_folder();
        let warrant = self.warrant();
        let Some(form) = self.import_file_form().filter(|form| !form.running) else {
            return Task::none();
        };
        if busy {
            form.note = Some("The project cannot be changed now".to_owned());
            return Task::none();
        }
        let Some((engine, state)) = engine.zip(state) else {
            form.note = Some("Godot is needed · choose it in File > Preferences".to_owned());
            return Task::none();
        };
        form.running = true;
        form.note = None;
        let (project, agreed) = (form.project.clone(), form.replacing);
        let (root, source) = (project.clone(), form.source.clone());
        let destination = form.destination.clone();
        spawn(
            move || {
                let places = (state.as_path(), engine.as_path(), root.as_path());
                let asked = (source.as_path(), destination.as_str());
                bring_in(warrant.as_ref(), places, asked, agreed)
            },
            move |answer| {
                let done = match answer {
                    Ok(done) => done,
                    Err(lost) => Err(lost.to_owned()),
                };
                Message::ImportFile(Msg::Done(project, done))
            },
        )
    }
}
