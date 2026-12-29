//! Where the engine and the user's own project are, as the user sets them.
//!
//! What is chosen here is stored with the other preferences and wins over the
//! environment variables that used to be the only way to say it; clearing a
//! field returns to them.

use super::files::{Action, Dialog};
use super::run::project;
use super::welcome::{self, Request};
use super::{Message, Studio, build};
use crate::storage::{Warning, preferences};
use iced::Task;
use iced::widget::operation;
use std::ffi::OsString;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

mod section;

pub use section::Section;

pub const ENGINE_FIELD: &str = "frameworks-settings-engine";
pub const PROJECT_FIELD: &str = "frameworks-settings-project";

/// Why the project stays the one it is: files of it are being written.
pub(super) const HELD: &str = "Wait for the write in this project to finish before changing it";

/// A closed project whose closing could not be stored.
const REOFFERED: &str =
    "Project closed, but that could not be saved · it may be offered again at the next start";

/// The engine the canon fixes; any other version generates other bindings.
const VERSION: &str = "4.8";
const PROBE_LIMIT: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Engine,
    Project,
}

/// What the preferences do at once, without waiting for Save.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    ReopenLast(bool),
    /// Take what is on disk, keeping the project of this session.
    Reload,
    /// Show another section; nothing is saved.
    Section(Section),
}

/// What a path says about itself, shown under its field as it is typed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Hint {
    /// Empty: the default applies, and this is what it is.
    Default(&'static str),
    Found,
    Problem(String),
}

#[derive(Clone, Debug)]
pub struct Form {
    engine: String,
    project: String,
    engine_hint: Hint,
    project_hint: Hint,
    error: Option<String>,
    /// The check of the engine that is running for this form, if one is.
    checking: Option<u64>,
    /// Whether a project was in use when the form was filled.
    open: bool,
    section: Section,
}

impl Form {
    fn new(engine: Option<&Path>, project: Option<&Path>) -> Self {
        let text =
            |path: Option<&Path>| path.map_or_else(String::new, |held| held.display().to_string());
        let mut form = Self {
            engine: text(engine),
            project: text(project),
            engine_hint: Hint::Found,
            project_hint: Hint::Found,
            error: None,
            checking: None,
            open: project.is_some(),
            section: Section::default(),
        };
        form.engine_hint = form.hint_of(Field::Engine, &form.engine);
        form.project_hint = form.hint_of(Field::Project, &form.project);
        form
    }

    /// An empty project field closes nothing, and says so over a project.
    fn hint_of(&self, field: Field, value: &str) -> Hint {
        match hint(field, value) {
            found if self.open && found == NO_PROJECT => KEPT,
            found => found,
        }
    }

    pub fn text(&self, field: Field) -> &str {
        match field {
            Field::Engine => &self.engine,
            Field::Project => &self.project,
        }
    }

    pub const fn hint(&self, field: Field) -> &Hint {
        match field {
            Field::Engine => &self.engine_hint,
            Field::Project => &self.project_hint,
        }
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn set(&mut self, field: Field, value: String) {
        self.error = None;
        self.checking = None;
        let found = self.hint_of(field, &value);
        match field {
            Field::Engine => (self.engine, self.engine_hint) = (value, found),
            Field::Project => (self.project, self.project_hint) = (value, found),
        }
    }
}

/// A path as pasted: Explorer's "Copy as path" wraps it in quotes.
fn typed(value: &str) -> &str {
    value.trim().trim_matches('"').trim()
}

/// What an empty project field stands for.
const NO_PROJECT: Hint =
    Hint::Default("No project is open · Run starts the editor's own sandbox project");

/// The same while a project is in use.
const KEPT: Hint = Hint::Default("Empty keeps the open project · Close Project closes it");

/// The same for the engine field.
fn default_engine(named: Option<OsString>) -> Hint {
    match named {
        None => Hint::Default("Not set · Build and Run need the Godot 4.8 executable"),
        Some(path) if Path::new(&path).is_file() => {
            Hint::Default("Using GDRUST_GODOT_BIN from the environment")
        }
        Some(_) => Hint::Problem(String::from("GDRUST_GODOT_BIN does not name a file")),
    }
}

fn hint(field: Field, value: &str) -> Hint {
    let value = typed(value);
    match field {
        Field::Engine if value.is_empty() => default_engine(std::env::var_os(project::ENGINE)),
        Field::Engine if Path::new(value).is_file() => Hint::Found,
        Field::Engine => Hint::Problem(String::from("This is not a file")),
        Field::Project if value.is_empty() => NO_PROJECT,
        Field::Project => match project::game_of(Some(value.into()), PathBuf::new()) {
            Ok(_) => Hint::Found,
            Err(why) => Hint::Problem(why),
        },
    }
}

/// The version an engine executable reports, asked of the executable itself
/// and given a limit: whatever was chosen is a program that gets run.
fn version(engine: &Path) -> Result<String, String> {
    let mut child = Command::new(engine)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| String::from("The file could not be started"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < PROBE_LIMIT => {
                std::thread::sleep(Duration::from_millis(20));
            }
            _ => {
                drop(child.kill());
                drop(child.wait());
                return Err(String::from("The file did not answer to --version"));
            }
        }
    }
    let mut said = String::new();
    if let Some(mut out) = child.stdout.take() {
        drop(out.by_ref().take(256).read_to_string(&mut said));
    }
    Ok(said.trim().to_owned())
}

/// The engine a form names, or why it cannot be used. Empty is the default.
fn chosen_engine(value: &str) -> Result<Option<PathBuf>, String> {
    let value = typed(value);
    if value.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(value);
    if !path.is_file() {
        return Err(String::from("The engine must be the Godot executable file"));
    }
    let said = version(&path)?;
    // The same rule a build applies, so what is saved here can compile.
    if builder::supported_engine(&said) {
        return Ok(Some(path));
    }
    let needed = ["Godot ", VERSION, " stable is required"].concat();
    Err([&needed, " · it says `", &said, "`"].concat())
}

fn chosen_project(value: &str) -> Result<Option<PathBuf>, String> {
    let value = typed(value);
    if value.is_empty() {
        return Ok(None);
    }
    match project::game_of(Some(value.into()), PathBuf::new()) {
        Ok(game) => Ok(Some(game.dir().to_path_buf())),
        Err(why) => Err(why),
    }
}

impl Studio {
    /// Read the stored choices at the start. What the file holds is what the
    /// next write must still find there.
    pub(super) fn load_preferences(&mut self) {
        let Some(file) = &self.preferences else {
            return;
        };
        match preferences::load(file) {
            Ok((held, expect)) => {
                crate::theme::set_contrast(held.contrast);
                self.prefs = held;
                self.preferences_expected = Ok(expect);
            }
            Err(unread) => {
                self.status = unread.message();
                self.preferences_expected = Err(self.status);
            }
        }
    }

    pub(super) fn change_preference(&mut self, change: Change) -> Task<Message> {
        match change {
            Change::ReopenLast(on) => self.set_reopen(on),
            Change::Reload => self.reload_preferences(),
            Change::Section(section) => self.show_section(section),
        }
        Task::none()
    }

    /// Saved as it is made: what cannot be saved is not shown as chosen.
    fn set_reopen(&mut self, on: bool) {
        if self.preferences.is_none() {
            return;
        }
        let before = self.prefs.reopen_last_project;
        self.prefs.reopen_last_project = on;
        let refused = match self.save_preferences() {
            Ok(warning) => {
                self.status = warning.map_or("Preferences saved", Warning::message);
                None
            }
            Err(why) => {
                self.prefs.reopen_last_project = before;
                self.status = why;
                Some(why)
            }
        };
        // Why writing stopped is already said beside Reload.
        if let Some(Dialog::Settings(form)) = &mut self.files.dialog {
            form.error = refused
                .filter(|_| self.preferences_expected.is_ok())
                .map(str::to_owned);
        }
    }

    fn reload_preferences(&mut self) {
        let engine = self.prefs.engine.clone();
        let open = self.project_path().map(Path::to_path_buf);
        self.load_preferences();
        if self.preferences_expected.is_err() {
            return;
        }
        if open.is_some() {
            self.prefs.project = open;
        }
        if engine != self.prefs.engine {
            self.authoring.forget();
            self.reference.discard();
            self.build.epoch = self.build.epoch.wrapping_add(1);
        }
        let engine = self.prefs.engine.as_deref();
        let reloaded = Form::new(engine, self.project_path());
        if let Some(Dialog::Settings(form)) = &mut self.files.dialog {
            **form = reloaded.keeping(form);
        }
        self.status = "Preferences reloaded";
    }

    pub(super) fn open_settings(&mut self) -> Task<Message> {
        if self.files.dialog.is_some() {
            // Asked again from inside them, for the engine field.
            self.show_section(Section::General);
            return Task::none();
        }
        let engine = self.prefs.engine.as_deref();
        let form = Form::new(engine, self.project_path());
        self.files.dialog = Some(Dialog::Settings(Box::new(form)));
        operation::focus(ENGINE_FIELD)
    }

    pub(super) fn type_setting(&mut self, field: Field, value: String) {
        if let Some(Dialog::Settings(form)) = &mut self.files.dialog {
            form.set(field, value);
        }
    }

    /// Take what the form says to be checked. The engine is a program that
    /// gets run, so it is asked away from the interface.
    fn begin_check(&mut self) -> Option<Check> {
        let Some(Dialog::Settings(form)) = &mut self.files.dialog else {
            return None;
        };
        if form.checking.is_some() {
            return None;
        }
        self.checks = self.checks.wrapping_add(1);
        form.checking = Some(self.checks);
        Some(Check {
            token: self.checks,
            engine: form.engine.clone(),
        })
    }

    pub(super) fn submit_settings(&mut self) -> Task<Message> {
        let Some(check) = self.begin_check() else {
            return Task::none();
        };
        self.status = "Checking the engine…";
        let token = check.token;
        build::spawn(
            move || check.run(),
            move |answer| {
                let answer = answer.map_err(str::to_owned).and_then(|engine| engine);
                Message::File(Action::Checked(token, answer))
            },
        )
    }

    /// Apply the form that asked for this answer, if it is still the one.
    pub(super) fn settings_checked(
        &mut self,
        token: u64,
        engine: Result<Option<PathBuf>, String>,
    ) -> Task<Message> {
        let open = self.project_path().map(Path::to_path_buf);
        let Some(Dialog::Settings(form)) = &mut self.files.dialog else {
            return Task::none();
        };
        if form.checking != Some(token) {
            return Task::none();
        }
        form.checking = None;
        // A field left empty, or as it was shown, asks for no project: the one
        // in use stays and is not looked at.
        let named = typed(&form.project);
        let kept = named.is_empty()
            || open.is_some_and(|held| named == typed(&held.display().to_string()));
        let found = engine.and_then(|engine| {
            let asked = if kept { None } else { chosen_project(named)? };
            Ok((engine, asked))
        });
        let (engine, asked) = match found {
            Ok(found) => found,
            Err(why) => {
                form.error = Some(why);
                return Task::none();
            }
        };
        if self.resources.busy() && asked.is_some() {
            form.error = Some(HELD.to_owned());
            return Task::none();
        }
        self.files.dialog = None;
        if engine != self.prefs.engine {
            self.authoring.forget();
            self.reference.discard();
            self.prefs.engine = engine;
            self.build.epoch = self.build.epoch.wrapping_add(1);
            self.status = "Preferences saved · they apply to the next Build and Run";
            self.store_preferences();
        } else if asked.is_none() {
            self.status = "Preferences unchanged";
        }
        // Another root is opened like any other folder, after the one in use
        // is closed.
        match asked {
            Some(root) => self.hub_message(welcome::Msg::Ask(Request::OpenFolder(root))),
            None => Task::none(),
        }
    }

    /// Work in `project` from now on, or in none: it is activated or closed
    /// here and nowhere else. The answer is what to say when the choice was not
    /// kept for the next start.
    pub(super) fn choose_project(&mut self, project: Option<PathBuf>) -> Option<&'static str> {
        let closed = project.is_none();
        if project.as_deref() != self.project_path() {
            self.reference.discard();
            self.hub.leave_bare();
            self.resources.close_composition();
            self.intake.stop();
            // What the last project generated is not this one's to export.
            self.build.generated = None;
        }
        self.project_active = !closed;
        self.prefs.project = project;
        self.read_modules();
        self.build.epoch = self.build.epoch.wrapping_add(1);
        match self.save_preferences() {
            Ok(warning) => warning.map(Warning::message),
            Err(_) if closed => Some(REOFFERED),
            Err(why) => Some(why),
        }
    }
}

/// The engine a form names, being checked.
struct Check {
    token: u64,
    engine: String,
}

impl Check {
    fn run(&self) -> Result<Option<PathBuf>, String> {
        chosen_engine(&self.engine)
    }
}

#[cfg(test)]
mod tests;
