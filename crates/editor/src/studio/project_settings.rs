//! Project Settings: the name and the main scene of the open project, as its
//! `project.godot` keeps them.

#[cfg(test)]
mod tests;
mod text;

pub(in crate::studio) use text::{main_scene, quoted};

use super::assets::{NO_PROJECT, resource_path};
use super::files::{Action, Dialog};
use super::settings::HELD;
use super::{Message, Studio};
use crate::storage::{self, Base, Disk, Expect, Fs as _, StoreError, Warning, manifest};
use iced::Task;
use iced::widget::operation;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub const NAME_FIELD: &str = "frameworks-project-name";
const SETTINGS: &str = "project.godot";
/// The largest settings file the reader of the format takes.
const LARGEST: usize = 16 << 20;
pub(in crate::studio) const UNNAMED: &str = "Enter a project name.";

/// What the main scene can be.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Choice {
    Unset,
    Scene(String),
}

impl fmt::Display for Choice {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(match self {
            Self::Unset => "Not set",
            Self::Scene(path) => path,
        })
    }
}

/// What was read, and what a write must still find.
#[derive(Clone, Debug)]
pub struct Held {
    base: Base,
    text: String,
    name: String,
    scene: Choice,
    choices: Vec<Choice>,
}

#[derive(Clone, Debug)]
pub struct Form {
    root: PathBuf,
    token: u64,
    held: Option<Held>,
    name: String,
    scene: Choice,
    error: Option<String>,
    saving: bool,
}

impl Form {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub const fn scene(&self) -> &Choice {
        &self.scene
    }

    pub fn choices(&self) -> &[Choice] {
        self.held.as_ref().map_or(&[], |held| &held.choices)
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Whether the settings were read, so they can be edited.
    pub const fn ready(&self) -> bool {
        self.held.is_some()
    }

    pub const fn saving(&self) -> bool {
        self.saving
    }
}

#[derive(Clone, Debug)]
pub enum Msg {
    Name(String),
    Scene(Choice),
    Read(u64, Result<Held, String>),
    Saved(u64, Result<Option<Warning>, String>),
}

fn unread(why: &str) -> String {
    ["Cannot read project.godot: ", why].concat()
}

fn unsaved(error: StoreError) -> String {
    ["Cannot save project.godot: ", error.message()].concat()
}

/// The settings file of the project in `root`, unless a link leads elsewhere.
fn file_of(root: &Path) -> Result<PathBuf, StoreError> {
    manifest::contained(&storage::resolve(root)?, Path::new(SETTINGS))
}

fn read(root: &Path) -> Result<Held, String> {
    let file = file_of(root).map_err(|error| unread(error.message()))?;
    let bytes = Disk
        .read(&file, LARGEST)
        .map_err(|error| unread(storage::classify(&error).message()))?;
    // The one reader of the format says whether it is sound, and the name.
    let (name, _) = builder::summary(root).map_err(|error| unread(&error.to_string()))?;
    let base = Base::of(&bytes);
    let text = String::from_utf8(bytes).map_err(|_| unread(StoreError::NotText.message()))?;
    let cancel = AtomicBool::new(false);
    let said = |error: std::io::Error| error.to_string();
    let files = builder::project_files(root, &["tscn", "scn"], &cancel).map_err(said)?;
    let mut paths: Vec<_> = files
        .iter()
        .filter_map(|file| resource_path(root, file))
        .collect();
    let scene = match main_scene(&text) {
        None => Choice::Unset,
        // The engine names it by unique id: show the scene that has it.
        Some(named) if named.starts_with("uid://") => {
            let scenes = builder::Scenes::read(root, &cancel).map_err(said)?;
            let mut assets = scenes.assets().into_iter();
            let of = assets.find(|held| held.uid == named);
            Choice::Scene(of.map_or_else(|| String::from(named), |held| held.path))
        }
        Some(named) => Choice::Scene(String::from(named)),
    };
    if let Choice::Scene(current) = &scene
        && !paths.contains(current)
    {
        paths.push(current.clone());
    }
    paths.sort();
    let scenes = paths.into_iter().map(Choice::Scene);
    Ok(Held {
        base,
        text,
        name: name.into_iter().collect(),
        scene,
        choices: std::iter::once(Choice::Unset).chain(scenes).collect(),
    })
}

/// The settings with what the form changed, or nothing when it changed none.
fn changed(held: &Held, name: &str, scene: &Choice) -> Option<String> {
    let mut made = held.text.clone();
    if name != held.name {
        made = text::with_entry(&made, text::NAME, Some(&quoted(name.trim())));
    }
    if *scene != held.scene {
        let value = match scene {
            Choice::Unset => None,
            Choice::Scene(path) => Some(quoted(path)),
        };
        made = text::with_entry(&made, text::MAIN_SCENE, value.as_deref());
    }
    (made != held.text).then_some(made)
}

fn write(root: &Path, base: Base, made: &str) -> Result<Option<Warning>, String> {
    let file = file_of(root).map_err(unsaved)?;
    storage::publish(&Disk, &file, made.as_bytes(), Expect::Matches(base))
        .map(|published| published.warning)
        .map_err(|failed| unsaved(failed.error))
}

/// The settings as the machine interface reads them.
pub(crate) struct Shown {
    pub(crate) base: Base,
    pub(crate) name: String,
    pub(crate) main_scene: Option<String>,
    pub(crate) scenes: Vec<String>,
}

pub(crate) fn shown_settings(root: &Path) -> Result<Shown, String> {
    let held = read(root)?;
    let scene = |choice: &Choice| match choice {
        Choice::Unset => None,
        Choice::Scene(path) => Some(path.clone()),
    };
    Ok(Shown {
        base: held.base,
        main_scene: scene(&held.scene),
        scenes: held.choices.iter().filter_map(scene).collect(),
        name: held.name,
    })
}

/// Why the settings were left as they were.
pub(crate) enum Kept {
    /// The file is not the one the change was made from.
    Stale,
    Refused(String),
    Failed(String),
}

/// What the dialog writes, from the file at `expected`: the name, the main
/// scene, or both. Whether anything changes is answered.
pub(crate) fn change_settings(
    root: &Path,
    expected: Base,
    (name, scene): (Option<&str>, Option<Option<&str>>),
    dry_run: bool,
) -> Result<bool, Kept> {
    let held = read(root).map_err(Kept::Failed)?;
    if held.base != expected {
        return Err(Kept::Stale);
    }
    let name = name.map_or(held.name.as_str(), |name| name);
    if name != held.name && name.trim().is_empty() {
        return Err(Kept::Refused(String::from(UNNAMED)));
    }
    let scene = scene.map_or_else(
        || held.scene.clone(),
        |scene| scene.map_or(Choice::Unset, |path| Choice::Scene(path.to_owned())),
    );
    if !held.choices.contains(&scene) {
        let why = "The main scene is a scene of the project, or none";
        return Err(Kept::Refused(String::from(why)));
    }
    let Some(made) = changed(&held, name, &scene) else {
        return Ok(false);
    };
    if !dry_run {
        write(root, held.base, &made).map_err(Kept::Failed)?;
    }
    Ok(true)
}

fn say(message: Msg) -> Action {
    Action::ProjectSettings(message)
}

impl Studio {
    fn project_form(&mut self, token: Option<u64>) -> Option<&mut Form> {
        match &mut self.files.dialog {
            Some(Dialog::Project(form)) if token.is_none_or(|token| form.token == token) => {
                Some(form)
            }
            _ => None,
        }
    }

    pub(super) fn open_project_settings(&mut self) -> Task<Message> {
        if self.files.dialog.is_some() {
            return Task::none();
        }
        let Some(root) = self.project_path().map(Path::to_path_buf) else {
            self.status = NO_PROJECT;
            return Task::none();
        };
        self.checks = self.checks.wrapping_add(1);
        let token = self.checks;
        self.files.ask(Dialog::Project(Box::new(Form {
            root: root.clone(),
            token,
            held: None,
            name: String::new(),
            scene: Choice::Unset,
            error: None,
            saving: false,
        })));
        let lost = unread(StoreError::Interrupted.message());
        self.background(say(Msg::Read(token, Err(lost))), move || {
            say(Msg::Read(token, read(&root)))
        })
    }

    pub(super) fn project_message(&mut self, message: Msg) -> Task<Message> {
        match message {
            Msg::Name(name) => {
                if let Some(form) = self.project_form(None).filter(|form| form.ready()) {
                    (form.name, form.error) = (name, None);
                }
            }
            Msg::Scene(scene) => {
                if let Some(form) = self.project_form(None).filter(|form| form.ready()) {
                    (form.scene, form.error) = (scene, None);
                }
            }
            Msg::Read(token, read) => {
                if let Some(form) = self.project_form(Some(token)) {
                    match read {
                        Ok(held) => {
                            form.name.clone_from(&held.name);
                            form.scene = held.scene.clone();
                            form.held = Some(held);
                            return operation::focus(NAME_FIELD);
                        }
                        Err(why) => form.error = Some(why),
                    }
                }
            }
            Msg::Saved(token, saved) => self.project_saved(token, saved),
        }
        Task::none()
    }

    pub(super) fn submit_project(&mut self) -> Task<Message> {
        let writing = self.resources.busy() || self.build.holding();
        let Some(form) = self.project_form(None).filter(|form| !form.saving) else {
            return Task::none();
        };
        let Some(held) = &form.held else {
            return Task::none();
        };
        let refused = if form.name.trim().is_empty() {
            Some(UNNAMED)
        } else {
            writing.then_some(HELD)
        };
        if let Some(why) = refused {
            form.error = Some(why.to_owned());
            return Task::none();
        }
        let Some(made) = changed(held, &form.name, &form.scene) else {
            self.files.dialog = None;
            self.status = "Project settings unchanged";
            return Task::none();
        };
        let (root, base, token) = (form.root.clone(), held.base, form.token);
        form.saving = true;
        let lost = unsaved(StoreError::Interrupted);
        self.background(say(Msg::Saved(token, Err(lost))), move || {
            say(Msg::Saved(token, write(&root, base, &made)))
        })
    }

    /// A write that was asked for is reported even when its dialog is gone.
    fn project_saved(&mut self, token: u64, saved: Result<Option<Warning>, String>) {
        match saved {
            Ok(warning) => {
                if self.project_form(Some(token)).is_some() {
                    self.files.dialog = None;
                }
                self.status = warning.map_or("Project settings saved", Warning::message);
            }
            Err(why) => match self.project_form(Some(token)) {
                Some(form) => (form.saving, form.error) = (false, Some(why)),
                None => self.status = "Project settings were not saved",
            },
        }
    }
}
