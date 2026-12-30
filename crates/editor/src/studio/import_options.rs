//! Tools > Import Options: how the engine imports one file of the project, and Reimport, as the
//! Import dock of Godot and the Inspector of an asset in Unity. It reads and writes what
//! `read_import_options` and `change_import_options` do.

use super::build::spawn;
use super::files::Dialog;
use super::run::project::engine;
use super::trust::{self, Warrant};
use super::{Message, Studio};
use builder::{ImportRecord, Json};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[cfg(test)]
mod tests;

/// The kinds of files whose import is chosen here.
const KINDS: [&str; 10] = [
    "glb", "gltf", "fbx", "png", "jpg", "jpeg", "webp", "svg", "wav", "ogg",
];

/// The file chosen, what its record says and what each option is to be.
#[derive(Debug, Default)]
pub struct Form {
    project: PathBuf,
    pub files: Vec<String>,
    pub path: Option<String>,
    pub record: Option<ImportRecord>,
    /// What each option of the record is to be, as the record writes it.
    pub values: Vec<String>,
    pub running: bool,
    pub note: Option<String>,
}

impl Form {
    fn opened(project: &Path) -> Result<Self, String> {
        let cancel = AtomicBool::new(false);
        let found = builder::project_files(project, &KINDS, &cancel);
        let found = found.map_err(|error| error.to_string())?;
        let shown = found.iter().filter_map(|file| {
            let inside = file.strip_prefix(project).ok()?.to_str()?;
            Some(["res://", &inside.replace('\\', "/")].concat())
        });
        let mut files: Vec<String> = shown.collect();
        files.sort();
        Ok(Self {
            project: project.to_path_buf(),
            files,
            ..Self::default()
        })
    }

    fn pick(&mut self, path: String) {
        let read = builder::import_record(&self.project, &path);
        self.note = None;
        self.record = match read {
            Ok(Some(record)) => Some(record),
            Ok(None) => {
                self.note = Some("Never imported: Reimport imports it".to_owned());
                None
            }
            Err(error) => {
                self.note = Some(error.to_string());
                None
            }
        };
        let options = self.record.iter().flat_map(|record| &record.options);
        self.values = options.map(|option| option.value.clone()).collect();
        self.path = Some(path);
    }

    /// The options that are to hold something else, by name.
    fn changes(&self) -> Result<Vec<(String, Json)>, String> {
        let options = self.record.iter().flat_map(|record| &record.options);
        let changed = options
            .zip(&self.values)
            .filter(|(option, value)| option.value != **value);
        changed
            .map(|(option, value)| {
                let held = builder::parse_json(value.trim());
                let why = || [&option.name, " cannot hold ", value].concat();
                Ok((option.name.clone(), held.ok_or_else(why)?))
            })
            .collect()
    }
}

#[derive(Clone, Debug)]
pub enum Msg {
    Open,
    Pick(String),
    Set(usize, String),
    Reimport,
    /// How the reimport of a file of a project ended.
    Done(PathBuf, String, Result<(), String>),
}

/// Write `changes` in the record of `asked` and have the engine import the file again.
fn reimport(
    warrant: Option<&Warrant>,
    (state, engine, project): (&Path, &Path, &Path),
    (asked, shown): (&str, Option<ImportRecord>),
    changes: &[(String, Json)],
) -> Result<(), String> {
    let _turn = super::run::importing();
    crate::storage::resource_tools::settled(state, project)?;
    trust::check(warrant)?;
    let cancel = AtomicBool::new(false);
    let said = |error: std::io::Error| error.to_string();
    let record = match shown {
        Some(record) => Some(record),
        None => {
            builder::record_to_change(engine, project, asked, changes, &cancel).map_err(said)?
        }
    };
    let record = record.ok_or("Godot did not import the file")?;
    let after = builder::with_import_options(&record, changes).map_err(said)?;
    if after != record.bytes {
        let bytes = (record.bytes.as_slice(), after.as_slice());
        builder::reimport(engine, project, asked, bytes, &cancel).map_err(said)?;
    }
    Ok(())
}

impl Studio {
    fn import_options_form(&mut self) -> Option<&mut Form> {
        match &mut self.files.dialog {
            Some(Dialog::ImportOptions(form)) => Some(form),
            _ => None,
        }
    }

    pub(in crate::studio) fn import_options_message(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Open => {
                (self.menu, self.submenu) = (None, None);
                let folder = self.project_folder();
                let opened = folder.map(|held| Form::opened(held.path()));
                let form = match opened {
                    Some(Ok(form)) => form,
                    Some(Err(why)) => Form {
                        note: Some(why),
                        ..Form::default()
                    },
                    None => Form {
                        note: Some("Open a project first".to_owned()),
                        ..Form::default()
                    },
                };
                self.files.dialog = Some(Dialog::ImportOptions(Box::new(form)));
            }
            Msg::Pick(path) => {
                if let Some(form) = self.import_options_form().filter(|form| !form.running) {
                    form.pick(path);
                }
            }
            Msg::Set(at, value) => {
                let form = self.import_options_form();
                if let Some(held) = form.and_then(|form| form.values.get_mut(at)) {
                    *held = value;
                }
            }
            Msg::Reimport => return self.start_reimport(),
            Msg::Done(project, path, done) => {
                if let Some(form) = self.import_options_form()
                    && form.project == project
                {
                    form.running = false;
                    form.pick(path);
                    form.note = Some(match done {
                        Ok(()) => "Imported".to_owned(),
                        Err(why) => why,
                    });
                }
            }
        }
        Task::none()
    }

    fn start_reimport(&mut self) -> Task<Message> {
        let blocked = self.composition_blocked().is_some();
        let busy = blocked || self.run.active() || self.build.building();
        let engine = engine(self.prefs.engine.as_deref()).ok();
        let state = self.state_folder();
        let warrant = self.warrant();
        let Some(form) = self.import_options_form().filter(|form| !form.running) else {
            return Task::none();
        };
        let Some(path) = form.path.clone() else {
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
        let changes = match form.changes() {
            Ok(changes) => changes,
            Err(why) => {
                form.note = Some(why);
                return Task::none();
            }
        };
        form.running = true;
        form.note = None;
        let (project, shown) = (form.project.clone(), form.record.clone());
        let (root, asked) = (project.clone(), path.clone());
        spawn(
            move || {
                let places = (state.as_path(), engine.as_path(), root.as_path());
                reimport(warrant.as_ref(), places, (&asked, shown), &changes)
            },
            move |answer| {
                let done = match answer {
                    Ok(done) => done,
                    Err(lost) => Err(lost.to_owned()),
                };
                Message::ImportOptions(Msg::Done(project, path, done))
            },
        )
    }
}
