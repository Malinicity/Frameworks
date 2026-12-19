//! Talking to a Godot editor that has the project open, and starting one.

use super::build::spawn;
use super::files::Dialog;
use super::{Message, Studio};
use builder::{Ask, Reply};
use iced::Task;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub enum Msg {
    /// Ask whether the project may get the plugin that listens in Godot.
    Settings,
    /// The plugin is in the project, or why not.
    Added(Result<(), String>),
    /// Whether an open editor has the scene in front, or one was started.
    Opened(Result<bool, String>),
    /// What an open editor said about the new library.
    Told(Result<Reply, String>),
}

/// What is shown in Godot: a scene and a class to select in it, or the
/// project.
pub(super) type Shown = Option<(String, Option<String>)>;

pub(super) const NO_PROJECT: &str = "Choose the folder of your project in File > Preferences first";

fn launch(engine: &Path, project: &Path, scene: Option<&str>) -> Result<(), String> {
    let mut command = std::process::Command::new(engine);
    command.arg("--editor").arg("--path").arg(project);
    command.args(scene);
    command.stdin(std::process::Stdio::null());
    command.stdout(std::process::Stdio::null());
    command.stderr(std::process::Stdio::null());
    match command.spawn() {
        Ok(_editor) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

/// Whether an open editor shows it; one is started when none answers.
fn open(engine: &Path, project: &Path, shown: &Shown) -> Result<bool, String> {
    if let Some((scene, class)) = shown {
        let class = class.as_deref();
        let said = builder::ask(project, Ask::Open { scene, class });
        match said.map_err(|error| error.to_string())? {
            Reply::Done => return Ok(true),
            Reply::Refused(why) => return Err(why),
            Reply::Silent => {}
        }
    }
    let scene = shown.as_ref().map(|(scene, _)| scene.as_str());
    launch(engine, project, scene).map(|()| false)
}

impl Studio {
    pub(super) fn bridge_message(&mut self, msg: Msg) -> Task<Message> {
        self.menu = None;
        self.submenu = None;
        match msg {
            Msg::Settings => match self.project_folder() {
                Some(folder) => {
                    let root = folder.path().to_path_buf();
                    self.files.ask(Dialog::Bridge(root));
                }
                None => self.status = NO_PROJECT,
            },
            Msg::Added(Ok(())) => {
                self.status = "Added · turn it on in Godot: Project > Project Settings > Plugins";
            }
            Msg::Added(Err(_)) => {
                self.status = "The plugin could not be added to addons/frameworks_bridge";
            }
            Msg::Opened(answer) => {
                self.status = match answer {
                    Ok(true) => "Godot shows the scene",
                    Ok(false) => "Godot is opening the project",
                    Err(_) => "Godot could not open it · check File > Preferences",
                };
            }
            Msg::Told(answer) => {
                self.status = match answer {
                    Ok(Reply::Done) => {
                        "Built · Godot offers to restart, and has the old library until then"
                    }
                    _ => "Built · if Godot has the project open, restart it to use the new library",
                };
            }
        }
        Task::none()
    }

    /// Put the plugin in the project: its author said yes.
    pub(super) fn add_bridge(&mut self, root: PathBuf) -> Task<Message> {
        spawn(
            move || builder::connect(&root).map_err(|error| error.to_string()),
            |answer| {
                let answer = answer.map_err(str::to_owned).and_then(|done| done);
                Message::Bridge(Msg::Added(answer))
            },
        )
    }

    pub(super) fn open_godot(&mut self, shown: Shown) -> Task<Message> {
        let Some(folder) = self.project_folder() else {
            self.status = NO_PROJECT;
            return Task::none();
        };
        let engine = match super::run::project::engine(self.prefs.engine.as_deref()) {
            Ok(engine) => engine,
            Err(error) => {
                self.status = error;
                return Task::none();
            }
        };
        let root = folder.path().to_path_buf();
        spawn(
            move || open(&engine, &root, &shown),
            |answer| {
                let answer = answer.map_err(str::to_owned).and_then(|done| done);
                Message::Bridge(Msg::Opened(answer))
            },
        )
    }

    /// The project has a new library, and Godot keeps the one it began with.
    pub(super) fn tell_godot(&mut self) -> Task<Message> {
        let Some(folder) = self.project_folder() else {
            return Task::none();
        };
        let root = folder.path().to_path_buf();
        spawn(
            move || builder::ask(&root, Ask::Built).map_err(|error| error.to_string()),
            |answer| {
                let answer = answer.map_err(str::to_owned).and_then(|done| done);
                Message::Bridge(Msg::Told(answer))
            },
        )
    }
}
