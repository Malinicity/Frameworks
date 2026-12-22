//! Where the engine and the user's own project are, as the user sets them.
//!
//! What is chosen here is stored with the other preferences and wins over the
//! environment variables that used to be the only way to say it; clearing a
//! field returns to them.

use super::files::{Action, Dialog};
use super::run::project;
use super::{Message, Studio, build};
use iced::Task;
use iced::widget::operation;
use std::ffi::OsString;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const ENGINE_FIELD: &str = "frameworks-settings-engine";
pub const PROJECT_FIELD: &str = "frameworks-settings-project";

/// Why the project stays the one it is: files of it are being written.
pub(super) const HELD: &str = "Wait for the write in this project to finish before changing it";

/// The engine the canon fixes; any other version generates other bindings.
const VERSION: &str = "4.8";
const PROBE_LIMIT: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Engine,
    Project,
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
        };
        form.engine_hint = hint(Field::Engine, &form.engine);
        form.project_hint = hint(Field::Project, &form.project);
        form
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
        let found = hint(field, &value);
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

/// What an empty project field stands for, given what the environment names.
fn default_project(named: Option<OsString>) -> Hint {
    let Some(named) = named else {
        return Hint::Default("Run starts the editor's own sandbox project");
    };
    match project::game_of(Some(named), PathBuf::new()) {
        Ok(_) => Hint::Default("Using FRAMEWORKS_PROJECT from the environment"),
        Err(why) => Hint::Problem(["FRAMEWORKS_PROJECT · ", &why].concat()),
    }
}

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
        Field::Project if value.is_empty() => default_project(std::env::var_os(project::OWN)),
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
    if said.starts_with(VERSION) {
        Ok(Some(path))
    } else {
        Err(["This is not Godot ", VERSION, " · it says `", &said, "`"].concat())
    }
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
    pub(super) fn open_settings(&mut self) -> Task<Message> {
        if self.files.dialog.is_some() {
            return Task::none();
        }
        self.files.dialog = Some(Dialog::Settings(Box::new(Form::new(
            self.prefs.engine.as_deref(),
            self.prefs.project.as_deref(),
        ))));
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
        let Some(Dialog::Settings(form)) = &mut self.files.dialog else {
            return Task::none();
        };
        if form.checking != Some(token) {
            return Task::none();
        }
        form.checking = None;
        let found = engine
            .and_then(|engine| chosen_project(&form.project).map(|project| (engine, project)));
        let (engine, project) = match found {
            Ok(found) => found,
            Err(why) => {
                form.error = Some(why);
                return Task::none();
            }
        };
        if self.resources.busy() && project != self.prefs.project {
            form.error = Some(HELD.to_owned());
            return Task::none();
        }
        self.files.dialog = None;
        if (&engine, &project) == (&self.prefs.engine, &self.prefs.project) {
            self.status = "Preferences unchanged";
            return Task::none();
        }
        if engine != self.prefs.engine {
            self.authoring.forget();
        }
        self.prefs.engine = engine;
        self.status = "Preferences saved · they apply to the next Build and Run";
        self.choose_project(project)
    }

    /// Build and run in `project` from now on, and the next time too.
    pub(super) fn choose_project(&mut self, project: Option<PathBuf>) -> Task<Message> {
        self.prefs.project = project;
        self.build.epoch = self.build.epoch.wrapping_add(1);
        self.store_preferences();
        self.settle_project()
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
