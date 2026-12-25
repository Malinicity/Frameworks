//! Copies written for use outside the editor: the generated crate, a copy of a
//! document and the draft of a report. None of them changes what a tab is bound
//! to, and a file that holds something else is replaced only after asking.

use super::{Dialog, Purpose};
use crate::storage::{self, Alias, Base, Disk, Expect, StoreError};
use crate::studio::Studio;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where cargo records the versions a crate was built with.
const LOCK: &str = "Cargo.lock";
const OPEN_DOCUMENT: &str = "That file is an open document. Save writes it; a copy goes elsewhere";
const IN_PROJECT: &str =
    "A copy inside the project would be a second document of it. Choose a folder outside";
const NOT_MADE: &str = "That folder could not be made";
const NOTHING: &str = "Nothing has been generated yet · Compile first";

#[derive(Debug)]
struct Output {
    path: PathBuf,
    bytes: Vec<u8>,
    /// What was there when it was looked at, which is all that may be replaced.
    expect: Expect,
}

/// Files waiting to be written together.
#[derive(Debug)]
pub struct Delivery {
    files: Vec<Output>,
    done: &'static str,
}

impl Delivery {
    /// Those of `files` that are not there already as they would be written.
    fn new(files: Vec<(PathBuf, Vec<u8>)>, done: &'static str) -> Result<Self, StoreError> {
        let mut held = Vec::with_capacity(files.len());
        for (path, bytes) in files {
            let expect = if path.exists() {
                storage::observe(&Disk, &path)?
            } else {
                Expect::Absent
            };
            if expect != Expect::Matches(Base::of(&bytes)) {
                held.push(Output {
                    path,
                    bytes,
                    expect,
                });
            }
        }
        Ok(Self { files: held, done })
    }

    /// The files that are there and would be replaced.
    pub(in crate::studio) fn replaced(&self) -> impl Iterator<Item = &Path> {
        let there = self
            .files
            .iter()
            .filter(|held| held.expect != Expect::Absent);
        there.map(|held| held.path.as_path())
    }

    fn write(self) -> Result<&'static str, &'static str> {
        for held in self.files {
            let parent = held.path.parent().ok_or(NOT_MADE)?;
            std::fs::create_dir_all(parent).map_err(|_| NOT_MADE)?;
            storage::resolve(&held.path)
                .and_then(|path| {
                    storage::publish(&Disk, &path, &held.bytes, held.expect)
                        .map_err(|failed| failed.error)
                })
                .map_err(StoreError::message)?;
        }
        Ok(self.done)
    }
}

impl Studio {
    /// Say why in the chooser, which stays for another choice.
    fn refuse_copy(&mut self, why: &'static str) {
        self.status = why;
        if let Some(Dialog::Browse(browser)) = &mut self.files.dialog {
            browser.fail(why, None);
        }
    }

    pub(super) fn write_delivery(&mut self, delivery: Delivery) {
        self.status = match delivery.write() {
            Ok(done) => done,
            Err(why) => why,
        };
    }

    fn deliver_files(&mut self, files: Vec<(PathBuf, Vec<u8>)>, done: &'static str) {
        match Delivery::new(files, done) {
            Ok(delivery) if delivery.replaced().next().is_some() => {
                self.files.ask(Dialog::Replace(Box::new(delivery)));
            }
            Ok(delivery) => {
                self.files.dialog = None;
                self.write_delivery(delivery);
            }
            Err(error) => self.refuse_copy(error.message()),
        }
    }

    /// Where a copy of a document is first offered: outside the project, which
    /// would count it as a second document.
    pub(super) fn copy_folder(&self) -> PathBuf {
        let chosen = self.files.folder.clone();
        let Some(project) = self.project_folder() else {
            return chosen;
        };
        let inside = storage::resolve(&chosen).is_ok_and(|held| project.holds(&held));
        match project.path().parent() {
            Some(parent) if inside => parent.to_path_buf(),
            _ => chosen,
        }
    }

    /// What the chooser was asked to write a copy for, at `path`.
    pub(super) fn deliver_copy(&mut self, purpose: Purpose, path: &Path) {
        match purpose {
            Purpose::Copy { key } => self.copy_document(key, path),
            Purpose::Source { stale } => self.copy_source(stale, path),
            Purpose::Report => {
                let text = self.issue_report();
                let files = Vec::from([(path.to_path_buf(), text.into_bytes())]);
                self.deliver_files(files, "Report draft written · nothing was sent");
            }
            _ => {}
        }
    }

    fn copy_document(&mut self, key: u64, path: &Path) {
        let path = match storage::resolve(path) {
            Ok(path) => path,
            Err(error) => return self.refuse_copy(error.message()),
        };
        let mut open = self.workspace.documents().iter();
        let taken = open.any(|document| {
            let held = document.path();
            held.is_some_and(|held| storage::compare_files(held, &path) != Alias::Distinct)
        });
        let saving = self
            .files
            .saving
            .iter()
            .any(|flight| storage::compare_files(flight.path(), &path) != Alias::Distinct);
        if taken || saving {
            return self.refuse_copy(OPEN_DOCUMENT);
        }
        let named = path
            .extension()
            .is_some_and(|held| held.eq_ignore_ascii_case(storage::EXTENSION));
        let folder = self.project_folder();
        if named && folder.is_some_and(|folder| folder.admits(&path)) {
            return self.refuse_copy(IN_PROJECT);
        }
        let Some(document) = self.workspace.get(key) else {
            return;
        };
        let data = match document.snapshot() {
            Ok(data) => data,
            Err(error) => return self.refuse_copy(error.message()),
        };
        match visual::document::encode(&data) {
            Ok(text) => {
                let files = Vec::from([(path, text.into_bytes())]);
                self.deliver_files(files, "Copy written · this tab is still on its own file");
            }
            Err(error) => self.refuse_copy(StoreError::Format(error).message()),
        }
    }

    fn copy_source(&mut self, stale: bool, folder: &Path) {
        let Some(generated) = self.build.generated.clone() else {
            return self.refuse_copy(NOTHING);
        };
        let mut files: Vec<_> = generated
            .files
            .iter()
            .chain(&generated.cores)
            .map(|file| {
                let path = file
                    .path
                    .split('/')
                    .fold(folder.to_path_buf(), |path, part| path.join(part));
                (path, file.text.clone().into_bytes())
            })
            .collect();
        // The versions it was built with, when this is what was built.
        let built = self.build.product.as_ref();
        let built = built.filter(|product| Arc::ptr_eq(&product.generated, &generated));
        if let Some(lock) = built.and_then(|held| std::fs::read(held.crate_dir.join(LOCK)).ok()) {
            files.push((folder.join(LOCK), lock));
        }
        let done = if stale {
            "Rust source copied · it is older than the document: Compile refreshes it"
        } else {
            "Rust source copied"
        };
        self.deliver_files(files, done);
    }
}
