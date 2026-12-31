//! A scene that inherits the one being composed. It is asked of the `create_scene` of the
//! machine interface, which previews it and says why not; what it wrote joins the history of
//! the panel, so Undo removes it and Redo writes it again.

use super::super::apply::{Direction, Pending};
use super::super::{Change, STALE};
use super::{Msg, State};
use crate::api::{Permission, Permissions, VERSION, Verb, Workspace, answer, number, object, text};
use crate::storage::resource_tools::{Batch, settled};
use crate::storage::{Disk, Expect, publish};
use crate::studio::build::spawn;
use crate::studio::trust;
use crate::studio::{Message, Studio};
use builder::Json;
use iced::Task;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const STAGED_FIRST: &str = "Apply or discard the staged edits to make an inherited scene";
const NO_SCENE: &str = "Choose the scene to inherit from first";
const PREVIEW_FIRST: &str = "Preview it first";
const UNWRITTEN: &str = "The request could not be written";
const NAME: &str = "New inherited scene";

#[derive(Clone, Debug)]
pub enum Heir {
    Open,
    Close,
    /// The `res://` path of the new scene.
    Path(String),
    /// The name of its root.
    Name(String),
    Preview,
    Previewed(Asked, Result<(), String>),
    Create,
    /// What the write of an operation left in the new file.
    Created(u64, Asked, Result<Vec<u8>, String>),
}

/// What `create_scene` is asked: the scene at `scene` inheriting the one at `base`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Asked {
    pub base: String,
    pub scene: String,
    pub name: String,
}

impl Asked {
    /// Ask the interface, which writes nothing on a dry run. A refusal is said in its words.
    pub fn ask(&self, project: &Path, dry_run: bool) -> Result<(), String> {
        let permissions = Permissions::of(&[Permission::Edit]);
        let workspace = Workspace::open(project, permissions).map_err(|why| why.message)?;
        let params = object([
            ("scene", text(&self.scene)),
            ("inherits", text(&self.base)),
            ("name", text(&self.name)),
            ("dry_run", Json::Bool(dry_run)),
        ]);
        let request = object([
            ("version", number(VERSION)),
            ("id", text("window")),
            ("verb", text(Verb::CreateScene.name())),
            ("params", params),
        ]);
        let request = request.write().ok_or_else(|| UNWRITTEN.to_owned())?;
        let outcome = answer(&workspace, request.as_bytes()).outcome;
        outcome.map(drop).map_err(|why| why.message)
    }

    fn file(&self, project: &Path) -> PathBuf {
        let relative = self.scene.strip_prefix("res://");
        project.join(relative.map_or(self.scene.as_str(), |held| held))
    }
}

/// A scene that was made: Undo removes it and Redo writes it again, neither over another's work.
/// One that another file uses by now stays, as a file that is used is not deleted either.
#[derive(Clone, Debug)]
pub struct Made {
    project: PathBuf,
    /// The `res://` path of the scene.
    scene: String,
    file: PathBuf,
    bytes: Vec<u8>,
}

impl Made {
    pub fn new(project: PathBuf, asked: &Asked, bytes: Vec<u8>) -> Self {
        Self {
            file: asked.file(&project),
            scene: asked.scene.clone(),
            project,
            bytes,
        }
    }

    pub fn replay(&self, again: bool) -> Result<(), String> {
        let said = |why: &str| [&self.file.to_string_lossy(), why].concat();
        if again {
            let written = publish(&Disk, &self.file, &self.bytes, Expect::Absent);
            return written.map(drop).map_err(|refusal| {
                [&said(" cannot be written again: "), &*refusal.error.said()].concat()
            });
        }
        let held =
            fs::read(&self.file).map_err(|error| said(&[": ", &error.to_string()].concat()))?;
        if held != self.bytes {
            return Err(said(" was changed since it was made · it is left as it is"));
        }
        let asked = std::slice::from_ref(&self.scene);
        let found = builder::asset_removal(&self.project, asked, &AtomicBool::new(false))
            .map_err(|why| why.to_string())?;
        if let Some(why) = found.held() {
            return Err([&why, " · it is left as it is"].concat());
        }
        fs::remove_file(&self.file).map_err(|error| said(&[": ", &error.to_string()].concat()))
    }
}

/// What is written for the new scene, and what was asked of it.
#[derive(Debug, Default)]
pub struct Form {
    pub scene: String,
    pub name: String,
    asking: Option<Asked>,
    previewed: Option<Asked>,
}

impl Form {
    /// Whether what is written now is what was previewed.
    pub fn ready(&self, base: Option<&str>) -> bool {
        let previewed = self.previewed.as_ref();
        previewed.is_some_and(|held| Some(held.base.as_str()) == base)
    }
}

const fn say(message: Heir) -> Message {
    Message::ResourceTools(super::super::Msg::Compose(Msg::Heir(message)))
}

impl State {
    fn heir_asked(&self) -> Option<Asked> {
        let form = self.heir.as_ref()?;
        Some(Asked {
            base: self.scene.clone()?,
            scene: form.scene.trim().to_owned(),
            name: form.name.trim().to_owned(),
        })
    }

    fn heir_changed(&mut self, message: Heir) {
        if matches!(message, Heir::Open) {
            self.picking = None;
            self.note = None;
            if !self.staged.is_empty() {
                self.note = Some(STAGED_FIRST.to_owned());
            } else if self.scene.is_none() {
                self.note = Some(NO_SCENE.to_owned());
            } else {
                self.heir = Some(Form::default());
            }
            return;
        }
        if matches!(message, Heir::Close) {
            self.heir = None;
            self.note = None;
            return;
        }
        let Some(form) = self.heir.as_mut() else {
            return;
        };
        match message {
            Heir::Path(typed) => {
                form.scene = typed;
                (form.asking, form.previewed) = (None, None);
            }
            Heir::Name(typed) => {
                form.name = typed;
                (form.asking, form.previewed) = (None, None);
            }
            Heir::Previewed(asked, found) => {
                if form.asking.as_ref() != Some(&asked) {
                    return;
                }
                form.asking = None;
                self.note = Some(match found {
                    Ok(()) => {
                        let words = [
                            &asked.scene,
                            " will inherit ",
                            &asked.base,
                            " · nothing is written yet",
                        ]
                        .concat();
                        form.previewed = Some(asked);
                        words
                    }
                    Err(why) => why,
                });
            }
            _ => {}
        }
    }
}

impl Studio {
    /// Why the made scene is not to be taken back.
    pub(in crate::studio::resource_tools) fn made_named_open(&self, made: &Made) -> Option<String> {
        self.named_open([made.scene.as_str()])
    }

    pub(super) fn heir_message(&mut self, message: Heir) -> Task<Message> {
        // A write that started is settled whatever the panel shows by then.
        if let Heir::Created(operation, asked, written) = message {
            return self.heir_made(operation, &asked, written);
        }
        if self.composition().is_none() {
            return Task::none();
        }
        match message {
            Heir::Preview => self.preview_heir(),
            Heir::Create => self.make_heir(),
            message => {
                self.resources.composing.heir_changed(message);
                Task::none()
            }
        }
    }

    fn preview_heir(&mut self) -> Task<Message> {
        let project = self.resource_project();
        let asked = self.resources.composing.heir_asked();
        let (Some(project), Some(asked)) = (project, asked) else {
            return Task::none();
        };
        if let Some(form) = self.resources.composing.heir.as_mut() {
            form.asking = Some(asked.clone());
            form.previewed = None;
        }
        let held = asked.clone();
        spawn(
            move || held.ask(&project, true),
            move |answer| {
                let found = answer.map_err(str::to_owned).and_then(|found| found);
                say(Heir::Previewed(asked, found))
            },
        )
    }

    fn make_heir(&mut self) -> Task<Message> {
        let blocked = self.composition_blocked();
        let asked = self.resources.composing.heir_asked();
        let previewed = self.resources.composing.heir.as_ref();
        if asked.is_none() || previewed.and_then(|form| form.previewed.as_ref()) != asked.as_ref() {
            self.resources.composing.note = Some(PREVIEW_FIRST.to_owned());
            return Task::none();
        }
        let project = self.resource_project();
        let state = self.state_folder();
        let warrant = self.admitted();
        let (None, Some(asked), Some(project), Some(state), Some(warrant)) =
            (blocked, asked, project, state, warrant)
        else {
            let why = blocked.map_or(STALE, |why| why);
            self.resources.composing.note = Some(why.to_owned());
            return Task::none();
        };
        let operation = self.begin_write(project.clone(), None);
        let held = asked.clone();
        spawn(
            move || {
                settled(&state, &project)?;
                trust::check(Some(&warrant))?;
                held.ask(&project, false)?;
                fs::read(held.file(&project)).map_err(|error| error.to_string())
            },
            move |answer| {
                let written = answer.map_err(str::to_owned).and_then(|written| written);
                say(Heir::Created(operation, asked, written))
            },
        )
    }

    fn heir_made(
        &mut self,
        operation: u64,
        asked: &Asked,
        written: Result<Vec<u8>, String>,
    ) -> Task<Message> {
        let Some(Pending { project, .. }) = self.answered_write(operation) else {
            return Task::none();
        };
        let held = &mut self.resources.composing;
        let bytes = match written {
            Ok(bytes) => bytes,
            Err(why) => {
                held.note = Some(why);
                return Task::none();
            }
        };
        let change = Change {
            name: String::from(NAME),
            batch: Batch {
                files: Vec::new(),
                moves: Vec::new(),
                pairs: Vec::new(),
            },
            made: Some(Made::new(project.clone(), asked, bytes)),
        };
        // What was staged meanwhile is of the scene it was staged on.
        if held.staged.is_empty() {
            held.heir = None;
            held.scene = Some(asked.scene.clone());
        }
        held.note = Some([&asked.scene, " was made · Undo removes it"].concat());
        if self.resources.project.as_ref() == Some(&project) {
            self.resources.record(change, Direction::Forward);
        }
        self.composed_after_write(operation, &project, &Ok(()))
    }
}
