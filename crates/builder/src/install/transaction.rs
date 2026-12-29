//! The recoverable change of an installation: a journal of the three texts
//! that are replaced, written before any of them, and an ownership record that
//! is written after all of them.

use super::formats::{Journal, Leaf, Record, Slot};
use super::{TEXT, engine_made, registered};
use crate::paths;
use compiler::Fnv;
use std::fs;
use std::io;
use std::path::PathBuf;

/// A publication that just happened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    Journal,
    VersionReady,
    Library,
    ListCompared,
    ListMoved,
    Descriptor,
    List,
    Record,
}

/// What the version folder of a publication holds before it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Folder {
    Absent,
    /// Its library was removed and the folder could not be.
    Empty,
    /// The very library, with what the engine made of it.
    Held,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Undo {
    Leave,
    RemoveCreated,
    RestoreBytes,
}

fn undo_action(
    before: Option<&[u8]>,
    after: Option<&[u8]>,
    actual: Option<&[u8]>,
) -> io::Result<Undo> {
    if actual == before {
        return Ok(Undo::Leave);
    }
    if actual != after {
        return Err(io::Error::other("external change during install"));
    }
    Ok(if before.is_some() {
        Undo::RestoreBytes
    } else {
        Undo::RemoveCreated
    })
}

/// The files of one project's installation, under its lock.
pub(super) struct Target {
    pub owned: PathBuf,
    pub descriptor: PathBuf,
    pub list: PathBuf,
    pub record: PathBuf,
    pub journal: PathBuf,
}

impl Target {
    /// Where a replacement of `path` is staged: in the state directory for the
    /// installer's own files, beside the file for the engine's list. Nothing
    /// half-written is ever left where the owned tree is checked.
    fn scratch(&self, path: &std::path::Path) -> PathBuf {
        match path.parent() {
            Some(parent) if path == self.list => parent.to_path_buf(),
            _ => self.owned.join("state"),
        }
    }

    fn library(&self, slot: &Slot) -> PathBuf {
        self.owned.join(&slot.version).join(slot.library())
    }

    /// The library of `slot` is there with the content it says.
    fn holds(&self, slot: &Slot) -> io::Result<bool> {
        let held = paths::read(&self.library(slot), slot.size)?;
        Ok(held.is_some_and(|bytes| {
            let mut sum = Fnv::new();
            sum.feed(&bytes);
            bytes.len() as u64 == slot.size && sum.finish() == slot.sum
        }))
    }

    /// Finish or undo a change a previous writer did not finish.
    pub fn recover(&self) -> io::Result<()> {
        let Some(bytes) = paths::read(&self.journal, TEXT * 8)? else {
            return Ok(());
        };
        let journal = Journal::parse(&bytes)?;
        let version = self.owned.join(&journal.version);
        if paths::present(&version)? {
            paths::ordinary(&version, true)?;
        }
        let record = journal
            .record
            .after
            .as_deref()
            .ok_or_else(|| io::Error::other("missing installation record"))?;
        let record = Record::parse(record)?;
        if record.version != journal.version {
            return Err(io::Error::other("journal version does not match record"));
        }
        let settlement = self.settle_list(&journal.list);
        let leaves = [
            (&self.record, &journal.record),
            (&self.list, &journal.list),
            (&self.descriptor, &journal.descriptor),
        ];
        let mut held = Vec::new();
        for (path, _) in &leaves {
            let max = if path.as_path() == self.list.as_path() {
                super::list::RECOVERY_LIMIT
            } else {
                TEXT
            };
            held.push(paths::read(path, max)?);
        }
        let done = leaves
            .iter()
            .zip(&held)
            .all(|((_, leaf), actual)| *actual == leaf.after);
        if done && settlement.is_ok() && self.holds(&record.slot())? {
            return paths::remove_file(&self.journal);
        }
        let mut conflict = settlement;
        for ((path, leaf), actual) in leaves.iter().zip(&held) {
            match undo_action(
                leaf.before.as_deref(),
                leaf.after.as_deref(),
                actual.as_deref(),
            ) {
                Ok(Undo::Leave) => {}
                Ok(_) if path.as_path() == self.list.as_path() => {
                    if conflict.is_ok() {
                        self.change_list(actual.as_deref(), leaf.before.as_deref(), &|_| Ok(()))?;
                    }
                }
                Ok(_) => paths::replace(
                    path,
                    &self.scratch(path),
                    actual.as_deref(),
                    leaf.before.as_deref(),
                )?,
                Err(error) => conflict = Err(error),
            }
        }
        conflict?;
        paths::remove_file(&self.journal)
    }

    /// Check what is there, then replace it, journal first and record last.
    pub fn publish(
        &self,
        record: &mut Record,
        library: &str,
        bytes: &[u8],
        after: &dyn Fn(Step) -> io::Result<()>,
    ) -> io::Result<PathBuf> {
        let held_record = paths::read(&self.record, TEXT)?;
        let held_descriptor = paths::read(&self.descriptor, TEXT)?;
        let held_list = paths::read(&self.list, TEXT)?;
        let previous = held_record.as_deref().map(Record::parse).transpose()?;
        match &previous {
            None => {
                let listed = super::listed(&held_list);
                if held_descriptor.is_some() || registered(listed)? == listed {
                    return Err(io::Error::other(
                        "an extension is installed that Frameworks does not own",
                    ));
                }
            }
            Some(old) => {
                let own = [old.descriptor(), old.linux_descriptor()];
                let held = held_descriptor.as_deref();
                if !own.iter().any(|text| held == Some(text.as_bytes())) {
                    return Err(io::Error::other("the extension file was changed"));
                }
                let slot = old.slot();
                if paths::present(&self.library(&slot))? && !self.holds(&slot)? {
                    return Err(io::Error::other("the installed library was changed"));
                }
            }
        }
        let kept = match (&previous, &record.origin) {
            (Some(old), Some(origin)) => old.kept(origin),
            _ => None,
        };
        record.other = match kept {
            Some(slot) if self.holds(&slot)? => Some(slot),
            _ => None,
        };
        let descriptor = record.descriptor().into_bytes();
        let list = registered(super::listed(&held_list))?;
        let version = self.owned.join(&record.version);
        let installed = version.join(library);
        let folder = if paths::present(&version)? {
            paths::ordinary(&version, true)?;
            // What the editor of Godot made of the library stays while it runs
            // and after it is ended.
            let (mut empty, mut ours) = (true, true);
            for entry in fs::read_dir(&version)? {
                let name = entry?.file_name();
                empty = false;
                ours &= name
                    .to_str()
                    .is_some_and(|name| name == library || engine_made(name, library));
            }
            if empty {
                Folder::Empty
            } else if ours && self.holds(&record.slot())? {
                Folder::Held
            } else {
                return Err(io::Error::other(
                    "the version directory holds something else",
                ));
            }
        } else {
            Folder::Absent
        };
        if previous.as_ref() == Some(record)
            && held_descriptor.as_deref() == Some(descriptor.as_slice())
            && held_list.as_deref() == Some(list.as_slice())
            && folder == Folder::Held
        {
            return Ok(installed);
        }

        self.clean_start()?;
        let staged = self
            .owned
            .join("state")
            .join(["pending-", &record.version].concat());
        if folder == Folder::Absent {
            let file = staged.join(library);
            if paths::present(&staged)? {
                paths::ordinary(&staged, true)?;
                for item in fs::read_dir(&staged)? {
                    if item?.file_name() != *library {
                        return Err(io::Error::other("unexpected staged entry"));
                    }
                }
            } else {
                paths::create_dir(&staged)?;
            }
            if !paths::present(&file)? {
                // The canonical staging name never contains a partial write.
                paths::replace(&file, &self.owned.join("state"), None, Some(bytes))?;
            }
            if paths::read(&file, record.size)?.as_deref() != Some(bytes) {
                return Err(io::Error::other("the staged library differs"));
            }
        }
        let journal = Journal {
            version: record.version.clone(),
            record: Leaf {
                before: held_record,
                after: Some(record.text()),
            },
            descriptor: Leaf {
                before: held_descriptor,
                after: Some(descriptor),
            },
            list: Leaf {
                before: held_list,
                after: Some(list),
            },
        };
        let encoded = journal.text();
        if Journal::parse(&encoded)?.text() != encoded {
            return Err(io::Error::other(
                "the installation journal cannot round-trip",
            ));
        }
        paths::replace(
            &self.journal,
            &self.scratch(&self.journal),
            None,
            Some(&encoded),
        )?;
        // From here a failure is undone; a cut reported by `after` is not, as a
        // process that stopped would not be.
        let cut = |step: Step| after(step);
        cut(Step::Journal)?;
        if folder != Folder::Held {
            cut(Step::VersionReady)?;
            let published = if folder == Folder::Empty {
                // Filled where it is: a program may sit in it. The library is
                // linked under its name, which fails if something appeared.
                paths::replace(&installed, &self.owned.join("state"), None, Some(bytes))
            } else if paths::present(&version)? {
                Err(io::Error::other("version appeared during install"))
            } else {
                paths::rename(&staged, &version)
            };
            self.or_undo(published)?;
        }
        cut(Step::Library)?;
        let leaf = &journal.descriptor;
        self.or_undo(paths::replace(
            &self.descriptor,
            &self.scratch(&self.descriptor),
            leaf.before.as_deref(),
            leaf.after.as_deref(),
        ))?;
        cut(Step::Descriptor)?;
        let leaf = &journal.list;
        let cut_seen = std::cell::Cell::new(false);
        let changed = self.change_list(leaf.before.as_deref(), leaf.after.as_deref(), &|step| {
            let answer = after(step);
            cut_seen.set(answer.is_err());
            answer
        });
        if cut_seen.get() {
            changed?;
        } else {
            self.or_undo(changed)?;
        }
        cut(Step::List)?;
        let checked = (|| -> io::Result<()> {
            let good = paths::read(&self.descriptor, TEXT)? == journal.descriptor.after
                && paths::read(&self.list, TEXT)? == journal.list.after
                && self.holds(&record.slot())?;
            if !good {
                return Err(io::Error::other("the installation does not read back"));
            }
            let leaf = &journal.record;
            paths::replace(
                &self.record,
                &self.scratch(&self.record),
                leaf.before.as_deref(),
                leaf.after.as_deref(),
            )
        })();
        self.or_undo(checked)?;
        cut(Step::Record)?;
        // Nothing is left to do for the installation itself.
        match paths::remove_file(&self.journal) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {}
            Err(error) => return Err(error),
        }
        Ok(installed)
    }

    fn or_undo(&self, made: io::Result<()>) -> io::Result<()> {
        match made {
            Ok(()) => Ok(()),
            Err(error) => {
                self.recover().map_err(|undo| {
                    io::Error::other([&error.to_string(), "; ", &undo.to_string()].concat())
                })?;
                Err(error)
            }
        }
    }
}
