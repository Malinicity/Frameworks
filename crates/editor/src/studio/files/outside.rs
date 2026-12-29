//! Noticing, when the window comes back, that the file of an open document was
//! changed or removed by another program. It is only said: no document is read
//! into and no file is written.

use super::Action;
use crate::storage::{Base, Disk, Fs};
use crate::studio::{Message, Studio};
use iced::Task;
use std::io::ErrorKind;
use std::path::PathBuf;
use visual::document::MAX_BYTES;

/// The status for as long as the line names the documents that differ.
const DIFFERS: &str = "An open document changed on disk";

/// A file to read, and the content a save may replace there without asking.
#[derive(Clone, Debug)]
struct Watched {
    key: u64,
    path: PathBuf,
    expected: Base,
}

/// A file that no longer holds that content.
#[derive(Clone, Debug)]
pub struct Found {
    watched: Watched,
    gone: bool,
}

/// Nothing is said of a file that agrees, or that cannot be read just now.
fn differs(watched: Watched) -> Option<Found> {
    let gone = match Disk.read(&watched.path, MAX_BYTES) {
        Ok(bytes) if Base::of(&bytes) == watched.expected => return None,
        Ok(_) => false,
        Err(error) if error.kind() == ErrorKind::NotFound => true,
        Err(_) => return None,
    };
    Some(Found { watched, gone })
}

impl Studio {
    /// Read the files of the open documents away from the interface.
    pub(in crate::studio) fn look_outside(&mut self) -> Task<Message> {
        let documents = self.workspace.documents().iter();
        let watched: Vec<Watched> = documents
            .filter(|document| {
                !self.files.is_saving(document.key()) && document.unverified().is_none()
            })
            .filter_map(|document| {
                Some(Watched {
                    key: document.key(),
                    path: document.path()?.to_path_buf(),
                    expected: document.expected_base()?,
                })
            })
            .collect();
        if watched.is_empty() {
            return Task::none();
        }
        self.background(Action::Looked(Vec::new()), move || {
            Action::Looked(watched.into_iter().filter_map(differs).collect())
        })
    }

    pub(super) fn finish_look(&mut self, found: Vec<Found>) -> Task<Message> {
        let mut said = Vec::new();
        let mut mergeable = false;
        for Found { watched, gone } in found {
            // One saved, merged or closed while it was read is left out.
            let held = self.workspace.get(watched.key).filter(|document| {
                !self.files.is_saving(watched.key)
                    && document.path() == Some(watched.path.as_path())
                    && document.expected_base() == Some(watched.expected)
            });
            let Some(document) = held else {
                continue;
            };
            mergeable |= !gone;
            let what = if gone {
                " is gone from disk"
            } else {
                " changed on disk"
            };
            said.push([document.name(), what].concat());
        }
        if !said.is_empty() {
            let advice = if mergeable {
                " · File > Merge External Changes, or save to be asked"
            } else {
                " · save to be asked"
            };
            self.files.outside = [&said.join(", "), advice].concat();
            self.status = DIFFERS;
        } else if self.status == DIFFERS {
            self.status = "";
        }
        Task::none()
    }

    /// What the line under the workspace says.
    pub(in crate::studio) fn footer_status(&self) -> &str {
        if self.status == DIFFERS {
            &self.files.outside
        } else {
            self.status
        }
    }
}
