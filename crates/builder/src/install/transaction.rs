//! The recoverable change of an installation: a journal of the three texts
//! that are replaced, written before any of them, and an ownership record that
//! is written after all of them.

use super::formats::{Journal, Leaf, Record};
use super::{TEXT, extension_text, registered};
use crate::paths;
use compiler::Fnv;
use std::fs;
use std::io;
use std::path::PathBuf;

/// A publication that just happened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    Journal,
    Library,
    Descriptor,
    List,
    Record,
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

    fn library(&self, record: &Record) -> PathBuf {
        self.owned.join(&record.version).join(record.library())
    }

    /// The installed library is there with the content the record says.
    fn holds(&self, record: &Record) -> io::Result<bool> {
        let held = paths::read(&self.library(record), record.size)?;
        Ok(held.is_some_and(|bytes| {
            let mut sum = Fnv::new();
            sum.feed(&bytes);
            bytes.len() as u64 == record.size && sum.finish() == record.sum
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
        let leaves = [
            (&self.record, &journal.record),
            (&self.list, &journal.list),
            (&self.descriptor, &journal.descriptor),
        ];
        let mut held = Vec::new();
        for (path, _) in &leaves {
            held.push(paths::read(path, TEXT)?);
        }
        let done = leaves
            .iter()
            .zip(&held)
            .all(|((_, leaf), actual)| *actual == leaf.after);
        let record = journal
            .record
            .after
            .as_deref()
            .map(Record::parse)
            .transpose()?;
        if done
            && record
                .as_ref()
                .is_some_and(|r| matches!(self.holds(r), Ok(true)))
        {
            return fs::remove_file(&self.journal);
        }
        let mut conflict = Ok(());
        for ((path, leaf), actual) in leaves.iter().zip(&held) {
            match undo_action(
                leaf.before.as_deref(),
                leaf.after.as_deref(),
                actual.as_deref(),
            ) {
                Ok(Undo::Leave) => {}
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
        fs::remove_file(&self.journal)
    }

    /// Check what is there, then replace it, journal first and record last.
    pub fn publish(
        &self,
        record: &Record,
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
                let expected = extension_text(&old.version, &old.library());
                if held_descriptor.as_deref() != Some(expected.as_bytes()) {
                    return Err(io::Error::other("the extension file was changed"));
                }
                if paths::present(&self.library(old))? && !self.holds(old)? {
                    return Err(io::Error::other("the installed library was changed"));
                }
            }
        }
        let descriptor = extension_text(&record.version, library).into_bytes();
        let list = registered(super::listed(&held_list))?;
        let version = self.owned.join(&record.version);
        let installed = version.join(library);
        let reused = if paths::present(&version)? {
            paths::ordinary(&version, true)?;
            let mut entries = fs::read_dir(&version)?;
            let only = entries.next().transpose()?;
            let alone = only.is_some_and(|e| e.file_name() == *library) && entries.next().is_none();
            if !alone || !self.holds(record)? {
                return Err(io::Error::other(
                    "the version directory holds something else",
                ));
            }
            true
        } else {
            false
        };
        if previous.as_ref() == Some(record)
            && held_descriptor.as_deref() == Some(descriptor.as_slice())
            && held_list.as_deref() == Some(list.as_slice())
            && reused
        {
            return Ok(installed);
        }

        // Stage the library where the rename that publishes it stays in place.
        let staged = self.owned.join("state").join(library);
        if paths::present(&staged)? {
            paths::ordinary(&staged, false)?;
            fs::remove_file(&staged)?;
        }
        if !reused {
            paths::new_file(&staged, bytes)?;
            if paths::read(&staged, record.size)?.as_deref() != Some(bytes) {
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
        paths::replace(
            &self.journal,
            &self.scratch(&self.journal),
            None,
            Some(&journal.text()),
        )?;
        // From here a failure is undone; a cut reported by `after` is not, as a
        // process that stopped would not be.
        let cut = |step: Step| after(step);
        cut(Step::Journal)?;
        let made = (|| -> io::Result<()> {
            if !reused {
                fs::create_dir(&version)?;
                fs::rename(&staged, &installed)?;
            }
            Ok(())
        })();
        self.or_undo(made)?;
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
        if leaf.before != leaf.after {
            self.or_undo(paths::replace(
                &self.list,
                &self.scratch(&self.list),
                leaf.before.as_deref(),
                leaf.after.as_deref(),
            ))?;
        }
        cut(Step::List)?;
        let checked = (|| -> io::Result<()> {
            let good = paths::read(&self.descriptor, TEXT)? == journal.descriptor.after
                && paths::read(&self.list, TEXT)? == journal.list.after
                && self.holds(record)?;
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
        match fs::remove_file(&self.journal) {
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
