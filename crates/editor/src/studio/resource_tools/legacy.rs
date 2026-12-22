//! What earlier versions left in a project: looked at off the thread of the interface, and taken
//! away, or set aside whole, only as it was shown.

use super::apply::Pending;
use super::{Msg, STALE};
use crate::storage::resource_tools::{Aside, remove_legacy, set_aside, settled, unrecognised};
use crate::studio::build::spawn;
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};

/// What one look at a project found.
#[derive(Clone, Debug, Default)]
pub struct Looked {
    pub legacy: Option<builder::Legacy>,
    pub aside: Vec<Aside>,
    /// Why nothing may write in the project.
    pub blocked: Option<String>,
    /// What could not be looked at.
    pub unread: Option<String>,
}

/// Settle an earlier change of `project` first, when `state` is given, then look at what is there.
fn look(state: Option<&Path>, project: &Path) -> Looked {
    let mut looked = Looked {
        blocked: state.and_then(|state| settled(state, project).err()),
        ..Looked::default()
    };
    match builder::find(project) {
        Ok(found) => {
            let (aside, refused) = unrecognised(project, &found);
            looked.aside = aside;
            looked.unread = Some(refused.join("\n")).filter(|why| !why.is_empty());
            looked.legacy = Some(found).filter(|found| !found.is_empty());
        }
        Err(error) => looked.unread = Some(error.to_string()),
    }
    looked
}

impl Studio {
    /// Look at `project` for the opening `open` of the dialog.
    pub(super) fn look_at(&self, open: u64, project: PathBuf) -> Task<Message> {
        // A write of this window holds the project, and settles it itself.
        let state = self.state_folder().filter(|_| !self.resources.busy);
        let asked = project.clone();
        spawn(
            move || look(state.as_deref(), &project),
            move |answer| {
                let found = match answer {
                    Ok(found) => found,
                    Err(why) => Looked {
                        unread: Some(why.to_owned()),
                        ..Looked::default()
                    },
                };
                Message::ResourceTools(Msg::Looked(open, asked, Box::new(found)))
            },
        )
    }

    /// What blocks the project is in the Output whether or not the dialog is still there.
    pub(super) fn looked(&mut self, open: u64, project: PathBuf, found: Looked) {
        let here = self.resource_project() == Some(project);
        self.project_settled(found.blocked.clone());
        if let Some(form) = self.resource_form()
            && here
            && form.open == open
        {
            form.legacy = found.legacy;
            form.aside = found.aside;
            if let Some(said) = found.blocked.or(found.unread) {
                form.note = Some(said);
            }
        }
    }

    /// Remove what is recognised, or set aside the folder at `folder` of those that are not.
    pub(super) fn take_legacy(&mut self, folder: Option<usize>) -> Task<Message> {
        let (Some(project), Some(state)) = (self.resource_project(), self.state_folder()) else {
            return Task::none();
        };
        if self.resources.busy {
            return Task::none();
        }
        let Some(form) = self.resource_form() else {
            return Task::none();
        };
        let (listed, aside) = match folder {
            None => (form.legacy.clone(), None),
            Some(at) => (None, form.aside.get(at).cloned()),
        };
        if listed.is_none() && aside.is_none() {
            form.note = Some(STALE.to_owned());
            return Task::none();
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let operation = self.begin_write(project.clone(), None);
        let backup = [&stamp.to_string(), "-", &operation.to_string()].concat();
        let backup = state.join("legacy-backup").join(backup);
        spawn(
            move || match (listed, aside) {
                (_, Some(shown)) => set_aside(&state, &project, &backup, &shown),
                (Some(shown), None) => remove_legacy(&state, &project, &backup, &shown),
                (None, None) => Ok(Vec::new()),
            },
            move |answer| {
                let done = answer.map_err(str::to_owned).and_then(|done| done);
                Message::ResourceTools(Msg::Removed(operation, done))
            },
        )
    }

    pub(super) fn removed(
        &mut self,
        operation: u64,
        done: Result<Vec<String>, String>,
    ) -> Task<Message> {
        let Some(Pending { project, .. }) = self.answered_write(operation) else {
            return Task::none();
        };
        let failed = done.is_err();
        let told = match done {
            Ok(lines) => lines.join(" · "),
            Err(why) => why,
        };
        if !self.told_of(&project, &told, failed) {
            return Task::none();
        }
        let Some(form) = self.resource_form() else {
            return Task::none();
        };
        form.note = Some(told).filter(|text| !text.is_empty());
        // What was shown is gone: nothing is taken again until it was looked at.
        form.legacy = None;
        form.aside = Vec::new();
        let open = form.open;
        self.look_at(open, project)
    }
}
