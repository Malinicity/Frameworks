//! Project Settings: the name, the main scene, the input map and the world
//! capacity of the open project, as its `project.godot` keeps them.

pub(in crate::studio) mod capture;
pub(in crate::studio) mod input;
mod limits;
mod machine;
#[cfg(test)]
mod tests;
mod text;

pub(in crate::studio) use builder::quoted;
pub(in crate::studio) use capture::Capture;
pub(crate) use machine::{Asked, Kept, change_settings, shown_settings};
pub(in crate::studio) use text::main_scene;

use super::assets::{NO_PROJECT, resource_path};
use super::files::{Action, Dialog};
use super::reference;
use super::run::project::ENGINE;
use super::settings::HELD;
use super::{Message, Studio};
use crate::storage::{self, Base, Disk, Expect, Fs as _, StoreError, Warning, manifest};
use builder::{InputAction, Writer};
use compiler::WorldLimit;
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
    actions: Vec<InputAction>,
    limits: limits::Texts,
}

#[derive(Clone, Debug)]
pub struct Form {
    root: PathBuf,
    token: u64,
    held: Option<Held>,
    name: String,
    scene: Choice,
    input: input::Panel,
    limits: limits::Texts,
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

    pub const fn input(&self) -> &input::Panel {
        &self.input
    }

    /// What is typed for a capacity of the world; empty leaves it to the core.
    pub fn limit(&self, limit: WorldLimit) -> &str {
        self.limits.get(&limit).map_or("", String::as_str)
    }

    pub fn capacity_summary(&self) -> String {
        limits::summary(&self.limits)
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
    Input(input::Msg),
    Limit(WorldLimit, String),
    Read(u64, Result<Held, String>),
    Saved(u64, Result<Written, String>),
}

/// What a save wrote.
#[derive(Clone, Copy, Debug)]
pub struct Written {
    warning: Option<Warning>,
    /// Whether the input actions changed, which the catalog lists.
    input: bool,
}

fn unread(why: &str) -> String {
    ["Cannot read project.godot: ", why].concat()
}

fn unsaved(error: StoreError) -> String {
    // A game that runs from Frameworks keeps project.godot from being written until it stops.
    let held = match error {
        // The message before it already ends its own sentence.
        StoreError::Denied => " Stop the game if it is running: its run holds the file",
        _ => "",
    };
    ["Cannot save project.godot: ", error.message(), held].concat()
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
    let actions = builder::input_actions(&text).map_err(|error| unread(&error.to_string()))?;
    let limits = limits::texts(&text);
    Ok(Held {
        base,
        text,
        limits,
        name: name.into_iter().collect(),
        scene,
        choices: std::iter::once(Choice::Unset).chain(scenes).collect(),
        actions,
    })
}

/// The settings with the name and main scene the form changed, or nothing when
/// it changed neither.
fn changed(held: &Held, name: &str, scene: &Choice) -> Result<Option<String>, String> {
    let said = |error: std::io::Error| ["Cannot save project.godot: ", &error.to_string()].concat();
    let mut made = held.text.clone();
    if name != held.name {
        let name = quoted(name.trim());
        made = text::with_entry(&made, text::NAME, Some(&name)).map_err(said)?;
    }
    if *scene != held.scene {
        let value = match scene {
            Choice::Unset => None,
            Choice::Scene(path) => Some(quoted(path)),
        };
        made = text::with_entry(&made, text::MAIN_SCENE, value.as_deref()).map_err(said)?;
    }
    Ok((made != held.text).then_some(made))
}

/// `made`, or else what was read, with the capacities of the world changed.
fn limited(
    held: &Held,
    made: Option<String>,
    changes: &[(WorldLimit, Option<u32>)],
) -> Result<Option<String>, String> {
    if changes.is_empty() {
        return Ok(made);
    }
    let text = made.as_deref().map_or(held.text.as_str(), |made| made);
    let written = builder::with_world_limits(text, changes)
        .map_err(|error| ["Cannot save project.godot: ", &error.to_string()].concat())?;
    Ok((written != held.text).then_some(written))
}

/// The text to publish: `made` with the input map, which may run the engine.
fn composed(
    held: &Held,
    made: Option<String>,
    input: Option<&[InputAction]>,
    writer: &Writer,
) -> std::io::Result<String> {
    let made = match made {
        Some(made) => made,
        None => held.text.clone(),
    };
    match input {
        Some(actions) => builder::with_input(&made, actions, writer),
        None => Ok(made),
    }
}

fn write(root: &Path, base: Base, made: &str) -> Result<Option<Warning>, String> {
    let file = file_of(root).map_err(unsaved)?;
    storage::publish(&Disk, &file, made.as_bytes(), Expect::Matches(base))
        .map(|published| published.warning)
        .map_err(|failed| unsaved(failed.error))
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
            input: input::Panel::default(),
            limits: limits::Texts::default(),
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
                            form.input = input::Panel::of(&held.actions);
                            form.limits.clone_from(&held.limits);
                            form.held = Some(held);
                            return operation::focus(NAME_FIELD);
                        }
                        Err(why) => form.error = Some(why),
                    }
                }
            }
            Msg::Limit(limit, typed) => {
                let ready = |form: &&mut Form| form.ready() && !form.saving;
                if let Some(form) = self.project_form(None).filter(ready) {
                    form.limits.insert(limit, typed);
                    form.error = None;
                }
            }
            Msg::Input(message) => {
                let ready = |form: &&mut Form| form.ready() && !form.saving;
                if let Some(form) = self.project_form(None).filter(ready) {
                    form.error = form.input.apply(message).err();
                }
            }
            Msg::Saved(token, saved) => return self.project_saved(token, saved),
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
        let prepared = form.input.actions().and_then(|actions| {
            let made = changed(held, &form.name, &form.scene)?;
            let asked = limits::changes(&held.limits, &form.limits)?;
            let made = limited(held, made, &asked)?;
            Ok((made, (actions != held.actions).then_some(actions)))
        });
        let (made, actions) = match prepared {
            Ok(prepared) => prepared,
            Err(why) => {
                form.error = Some(why);
                return Task::none();
            }
        };
        if made.is_none() && actions.is_none() {
            self.files.dialog = None;
            self.status = "Project settings unchanged";
            return Task::none();
        }
        let (root, token) = (form.root.clone(), form.token);
        let held = held.clone();
        form.saving = true;
        let engine = self.prefs.engine.clone();
        let engine = engine.or_else(|| std::env::var_os(ENGINE).map(PathBuf::from));
        let scratch = self.build.store.clone();
        let lost = unsaved(StoreError::Interrupted);
        self.background(say(Msg::Saved(token, Err(lost))), move || {
            let cancel = AtomicBool::new(false);
            // Without a folder of its own there is nowhere to run the engine.
            let writer = Writer {
                engine: engine.as_deref().filter(|_| scratch.is_some()),
                scratch: match &scratch {
                    Some(held) => held,
                    None => Path::new(""),
                },
                cancel: &cancel,
            };
            let input = actions.is_some();
            let saved = composed(&held, made, actions.as_deref(), &writer)
                .map_err(|error| ["Cannot save project.godot: ", &error.to_string()].concat())
                .and_then(|made| write(&root, held.base, &made))
                .map(|warning| Written { warning, input });
            say(Msg::Saved(token, saved))
        })
    }

    /// A write that was asked for is reported even when its dialog is gone.
    fn project_saved(&mut self, token: u64, saved: Result<Written, String>) -> Task<Message> {
        match saved {
            Ok(written) => {
                if self.project_form(Some(token)).is_some() {
                    self.files.dialog = None;
                }
                let warning = written.warning.map(Warning::message);
                self.status = warning.map_or("Project settings saved", |held| held);
                if written.input {
                    return self.list_actions();
                }
            }
            Err(why) => match self.project_form(Some(token)) {
                Some(form) => (form.saving, form.error) = (false, Some(why)),
                None => self.status = "Project settings were not saved",
            },
        }
        Task::none()
    }

    /// Have the input nodes list the actions as they are now: a sync of the
    /// catalog, or in Safe Mode, which runs nothing, the stored one again.
    fn list_actions(&mut self) -> Task<Message> {
        if self.stranger().is_some() {
            self.load_reference()
        } else {
            self.reference(reference::Msg::Sync)
        }
    }
}
