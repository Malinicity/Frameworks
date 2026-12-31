//! Deleting asset files from the window: choose them, see what names them or confirm, delete.
//! What is refused, and where the copies are kept, is what the interface does.

use super::{Msg, NO_PROJECT};
use crate::storage::nonce;
use crate::studio::build::{Line, spawn};
use crate::studio::{Message, Studio};
use builder::{Level, Removal, Unused};
use iced::Task;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const NO_STATE: &str = "There is no folder of the editor to keep a copy in, so nothing is deleted";
const DELETED: &str = "Deleted · a copy is kept in the folder of the editor";
const KEPT: &str = "Not deleted · see the Output";

#[derive(Clone, Debug)]
pub enum Step {
    Open,
    Listed(u64, Result<Arc<Unused>, String>),
    /// Show every asset file, not only those nothing names.
    Every(bool),
    Choose(String),
    /// Ask what names the chosen files.
    Review,
    Reviewed(u64, Result<Arc<Removal>, String>),
    Delete,
    Deleted(u64, Result<(), String>),
    Back,
}

#[derive(Clone, Debug, Default)]
pub struct Removing {
    pub listed: Option<Result<Arc<Unused>, String>>,
    pub every: bool,
    pub chosen: BTreeSet<String>,
    /// What deleting the chosen files would take, once it was asked.
    pub review: Option<Result<Arc<Removal>, String>>,
    pub waiting: bool,
    token: u64,
}

#[cfg(test)]
impl Removing {
    pub(super) const fn token_of(&self) -> u64 {
        self.token
    }
}

/// Delete what `shown` says, as the builder allows it: a copy of each file goes to a folder of
/// its own under `state`, which is answered.
pub(crate) fn delete_assets(
    root: &Path,
    asked: &[String],
    shown: &Removal,
    state: &Path,
) -> Result<PathBuf, String> {
    let keep = state.join("deleted").join(nonce().to_string());
    builder::remove_assets(root, asked, shown, &keep, &AtomicBool::new(false))?;
    Ok(keep)
}

impl Studio {
    fn removing(&mut self) -> Option<&mut Removing> {
        self.asset_form().and_then(|form| form.removing.as_mut())
    }

    pub(super) fn removing_message(&mut self, step: Step) -> Task<Message> {
        match step {
            Step::Open => {
                if let Some(form) = self.asset_form() {
                    form.removing = Some(Removing::default());
                    return self.list_removable();
                }
            }
            Step::Back => {
                if let Some(form) = self.asset_form() {
                    match &mut form.removing {
                        Some(held) if held.review.is_some() => held.review = None,
                        _ => form.removing = None,
                    }
                }
            }
            Step::Listed(token, listed) => {
                if let Some(held) = self.removing().filter(|held| held.token == token) {
                    (held.listed, held.waiting) = (Some(listed), false);
                }
            }
            Step::Every(every) => {
                if let Some(held) = self.removing() {
                    held.every = every;
                }
            }
            Step::Choose(path) => {
                if let Some(held) = self.removing()
                    && held.review.is_none()
                    && !held.chosen.remove(&path)
                {
                    held.chosen.insert(path);
                }
            }
            Step::Review => return self.review_removal(),
            Step::Reviewed(token, found) => {
                if let Some(held) = self.removing().filter(|held| held.token == token) {
                    (held.review, held.waiting) = (Some(found), false);
                }
            }
            Step::Delete => return self.delete_chosen(),
            Step::Deleted(token, done) => return self.deleted(token, done),
        }
        Task::none()
    }

    /// The project and the number of a new question, when nothing is waited for.
    fn removal_question(&mut self) -> Option<(PathBuf, u64)> {
        let Some(folder) = self.project_folder() else {
            self.status = NO_PROJECT;
            return None;
        };
        let root = folder.path().to_path_buf();
        self.checks = self.checks.wrapping_add(1);
        let token = self.checks;
        let held = self.removing().filter(|held| !held.waiting)?;
        (held.token, held.waiting) = (token, true);
        Some((root, token))
    }

    fn list_removable(&mut self) -> Task<Message> {
        let Some((root, token)) = self.removal_question() else {
            return Task::none();
        };
        spawn(
            move || builder::unused_assets(&root, &AtomicBool::new(false)).map(Arc::new),
            move |answer| {
                let listed = answer.map_err(str::to_owned).and_then(|held| held);
                Message::Assets(Msg::Removing(Step::Listed(token, listed)))
            },
        )
    }

    fn chosen(&mut self) -> Vec<String> {
        let held = self.removing();
        held.map_or_else(Vec::new, |held| held.chosen.iter().cloned().collect())
    }

    fn review_removal(&mut self) -> Task<Message> {
        let asked = self.chosen();
        if asked.is_empty() {
            return Task::none();
        }
        let Some((root, token)) = self.removal_question() else {
            return Task::none();
        };
        spawn(
            move || {
                let found = builder::asset_removal(&root, &asked, &AtomicBool::new(false));
                found.map(Arc::new).map_err(|why| why.to_string())
            },
            move |answer| {
                let found = answer.map_err(str::to_owned).and_then(|found| found);
                Message::Assets(Msg::Removing(Step::Reviewed(token, found)))
            },
        )
    }

    fn delete_chosen(&mut self) -> Task<Message> {
        let held = self.removing().and_then(|held| held.review.clone());
        let Some(Ok(shown)) = held else {
            return Task::none();
        };
        let files = shown.files.iter().map(|file| file.path.as_str());
        let refused = shown.held().or_else(|| {
            let built = self.build.holding().then(|| String::from(super::HELD));
            built.or_else(|| self.named_open(files))
        });
        let state = self.state_folder();
        let refused = refused.or_else(|| state.is_none().then(|| String::from(NO_STATE)));
        if let Some(why) = refused {
            if let Some(held) = self.removing() {
                held.review = Some(Err(why));
            }
            return Task::none();
        }
        let asked = self.chosen();
        let (Some(state), Some((root, token))) = (state, self.removal_question()) else {
            return Task::none();
        };
        spawn(
            move || delete_assets(&root, &asked, &shown, &state).map(drop),
            move |answer| {
                let done = answer.map_err(str::to_owned).and_then(|done| done);
                Message::Assets(Msg::Removing(Step::Deleted(token, done)))
            },
        )
    }

    /// What deleting ended with stands whatever the dialog shows by now: the files may be gone.
    fn deleted(&mut self, token: u64, done: Result<(), String>) -> Task<Message> {
        let asked = self.removing().filter(|held| held.token == token);
        match (asked, done) {
            (Some(held), Err(why)) => {
                (held.review, held.waiting) = (Some(Err(why)), false);
                return Task::none();
            }
            (Some(held), Ok(())) => {
                (held.review, held.listed, held.waiting) = (None, None, false);
                held.chosen.clear();
            }
            (None, Err(why)) => {
                self.build.lines.push(Line {
                    level: Level::Error,
                    text: ["Delete asset files · ", &why].concat(),
                    target: None,
                });
                self.status = KEPT;
                return Task::none();
            }
            (None, Ok(())) => {}
        }
        self.status = DELETED;
        // The rows of the list behind are placed by number: the opened one may be another now.
        if let Some(form) = self.asset_form() {
            form.chosen = None;
        }
        Task::batch([self.list_removable(), self.reread_assets()])
    }
}
