//! Publishing several documents as one operation, against a real folder, with
//! the process stopped or raced at the points that matter.

use super::*;
use crate::storage::disk::Held;
use crate::storage::journal::{self, Change, Recovered, SetResult};
use std::cell::Cell;
use std::fs::OpenOptions;

mod transient;

/// Two saved documents and a separate folder for journals.
struct Set {
    documents: Scratch,
    journals: Scratch,
    paths: [PathBuf; 2],
    before: [Base; 2],
}

fn set() -> Result<Set, Box<dyn std::error::Error>> {
    let documents = Scratch::new()?;
    let paths = [
        documents.file("player.fwdoc"),
        documents.file("enemy.fwdoc"),
    ];
    let [player, enemy] = &paths;
    let before = [create(player, "Player")?, create(enemy, "Enemy")?];
    Ok(Set {
        documents,
        journals: Scratch::new()?,
        paths,
        before,
    })
}

impl Set {
    fn changes(&self) -> Result<Vec<Change>, Failure> {
        let names = ["PlayerNext", "EnemyNext"];
        let parts = self.paths.iter().zip(self.before).zip(names);
        parts
            .map(|((path, expect), name)| {
                Ok(Change {
                    path: path.clone(),
                    bytes: text(name)?.into_bytes(),
                    expect,
                })
            })
            .collect()
    }

    fn publish(&self, files: &impl Fs) -> Result<SetResult, Failure> {
        let changes = self.changes()?;
        Ok(journal::publish(files, self.journals.path(), &changes))
    }

    fn recover(&self) -> Vec<Recovered> {
        journal::recover(&Disk, self.journals.path())
    }

    fn holds(&self, names: [&str; 2]) -> Result<bool, Box<dyn std::error::Error>> {
        let [player, enemy] = &self.paths;
        let [first, second] = names;
        Ok(fs::read_to_string(player)? == text(first)?
            && fs::read_to_string(enemy)? == text(second)?)
    }
}

/// The real disk, failing the nth call of one operation.
#[derive(Default)]
struct Failing {
    replace_at: Option<usize>,
    fill_at: Option<usize>,
    /// The disk is full when the folder of journals is given its name.
    full_origin: bool,
    replaced: Cell<usize>,
    filled: Cell<usize>,
}

fn count(calls: &Cell<usize>) -> usize {
    let call = calls.get();
    calls.set(call + 1);
    call
}

fn is_document(path: &Path) -> bool {
    let name = path.file_name().map(|name| name.to_string_lossy());
    name.is_some_and(|name| name.contains(".fwdoc") || name.contains(".tscn"))
}

#[test]
fn large_scenes_stopped_between_them_are_finished_by_recovery() -> Outcome {
    let scratch = Scratch::new()?;
    let journals = scratch.file("journals");
    std::fs::create_dir_all(&journals)?;
    let journals = Disk.resolve(&journals).map_err(|error| error.message())?;
    let scene = |held: &str| {
        let data = held.repeat(40 << 20);
        [
            "[gd_scene format=3]\n\n[resource]\ndata = \"",
            &data,
            "\"\n",
        ]
        .concat()
    };
    let (before, after) = (scene("A"), scene("B"));
    let mut changes = Vec::new();
    for name in ["one.tscn", "two.tscn"] {
        std::fs::write(scratch.file(name), &before)?;
        changes.push(Change {
            path: Disk
                .resolve(&scratch.file(name))
                .map_err(|error| error.message())?,
            bytes: after.clone().into_bytes(),
            expect: Base::of(before.as_bytes()),
        });
    }
    let files = Failing {
        replace_at: Some(1),
        ..Failing::default()
    };
    let result = journal::publish(&files, &journals, &changes);
    assert!(matches!(result, SetResult::Incomplete { .. }));
    journal::recover(&Disk, &journals);
    for change in &changes {
        assert!(
            std::fs::read(&change.path)? == change.bytes,
            "{:?}",
            change.path
        );
    }
    Ok(())
}

impl Fs for Failing {
    fn read(&self, path: &Path, limit: usize) -> io::Result<Vec<u8>> {
        Disk.read(path, limit)
    }
    fn create(&self, path: &Path) -> io::Result<()> {
        Disk.create(path)
    }
    fn fill(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if is_document(path) && Some(count(&self.filled)) == self.fill_at {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let name = path.file_name().map(|name| name.to_string_lossy());
        if self.full_origin && name.is_some_and(|name| name.starts_with(".origin.")) {
            return Err(io::ErrorKind::StorageFull.into());
        }
        Disk.fill(path, bytes)
    }
    fn resolve(&self, path: &Path) -> Result<PathBuf, StoreError> {
        Disk.resolve(path)
    }
    fn link(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        Disk.link(staged, destination)
    }
    fn hold(&self, path: &Path) -> io::Result<Held> {
        Disk.hold(path)
    }
    fn replace(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        if is_document(destination) && Some(count(&self.replaced)) == self.replace_at {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Disk.replace(staged, destination)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        Disk.remove(path)
    }
}

/// Stopped between the first document and the second.
fn interrupted() -> Result<Set, Box<dyn std::error::Error>> {
    let set = set()?;
    let files = Failing {
        replace_at: Some(1),
        ..Failing::default()
    };
    let result = set.publish(&files)?;
    assert!(matches!(
        result,
        SetResult::Incomplete {
            published: _,
            error: StoreError::Denied,
            ..
        }
    ));
    let count = match &result {
        SetResult::Incomplete { published, .. } => published.len(),
        _ => 0,
    };
    assert_eq!(count, 1);
    assert!(set.holds(["PlayerNext", "Enemy"])?);
    Ok(set)
}

#[test]
fn a_set_is_published_whole_and_leaves_nothing_behind() -> Outcome {
    let set = set()?;
    let result = set.publish(&Disk)?;
    let SetResult::Committed(bases) = result else {
        return Err("the set was not committed".into());
    };
    assert_eq!(bases.len(), 2);
    assert!(set.holds(["PlayerNext", "EnemyNext"])?);
    assert_eq!(set.documents.entries()?, 2);
    assert_eq!(
        set.journals.entries()?,
        1,
        "only the name of the folder is left"
    );
    Ok(())
}

#[test]
fn one_destination_changed_by_another_program_refuses_the_whole_set() -> Outcome {
    let set = set()?;
    let [_, enemy] = &set.paths;
    fs::write(enemy, text("Theirs")?)?;
    let result = set.publish(&Disk)?;
    assert!(matches!(
        result,
        SetResult::Refused {
            error: StoreError::Changed,
            ref path,
        } if path == enemy
    ));
    assert!(set.holds(["Player", "Theirs"])?);
    assert_eq!(set.documents.entries()?, 2);
    assert_eq!(set.journals.entries()?, 0);
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_read_only_destination_refuses_the_whole_set() -> Outcome {
    let set = set()?;
    let [_, enemy] = &set.paths;
    let mut permissions = fs::metadata(enemy)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(enemy, permissions.clone())?;
    let result = set.publish(&Disk);
    #[expect(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(enemy, permissions)?;
    assert!(matches!(
        result?,
        SetResult::Refused {
            error: StoreError::Denied,
            ref path,
        } if path == enemy
    ));
    assert!(set.holds(["Player", "Enemy"])?);
    assert_eq!(set.documents.entries()?, 2);
    assert_eq!(set.journals.entries()?, 0);
    Ok(())
}

#[test]
fn a_full_disk_while_staging_the_second_document_refuses_the_whole_set() -> Outcome {
    let set = set()?;
    let files = Failing {
        fill_at: Some(1),
        ..Failing::default()
    };
    let result = set.publish(&files)?;
    assert!(matches!(
        result,
        SetResult::Refused {
            error: StoreError::DiskFull,
            ..
        }
    ));
    assert!(set.holds(["Player", "Enemy"])?);
    assert_eq!(set.documents.entries()?, 2);
    assert_eq!(set.journals.entries()?, 0);
    Ok(())
}

#[test]
fn a_failure_before_any_document_is_replaced_is_a_refusal() -> Outcome {
    let set = set()?;
    let files = Failing {
        replace_at: Some(0),
        ..Failing::default()
    };
    let result = set.publish(&files)?;
    assert!(matches!(
        result,
        SetResult::Refused {
            error: StoreError::Denied,
            ..
        }
    ));
    assert!(set.holds(["Player", "Enemy"])?);
    assert_eq!(set.documents.entries()?, 2);
    assert_eq!(
        set.journals.entries()?,
        1,
        "only the name of the folder is left"
    );
    Ok(())
}

#[test]
fn a_set_stopped_between_documents_is_finished_by_recovery() -> Outcome {
    let set = interrupted()?;
    let recovered = set.recover();
    assert!(matches!(recovered.as_slice(), [Recovered::Completed(files)] if files.len() == 2));
    assert!(set.holds(["PlayerNext", "EnemyNext"])?);
    assert_eq!(set.documents.entries()?, 2);
    assert_eq!(
        set.journals.entries()?,
        1,
        "only the name of the folder is left"
    );
    Ok(())
}

#[test]
fn recovery_replaces_nothing_when_a_document_was_edited_since() -> Outcome {
    let set = interrupted()?;
    let [_, enemy] = &set.paths;
    fs::write(enemy, text("Theirs")?)?;
    let recovered = set.recover();
    let [Recovered::Conflicted { path, kept }] = recovered.as_slice() else {
        return Err("the conflict was not reported".into());
    };
    assert_eq!(path, enemy);
    assert!(set.holds(["PlayerNext", "Theirs"])?);
    let [staged] = kept.as_slice() else {
        return Err("the unpublished content was not named".into());
    };
    assert_eq!(fs::read_to_string(staged)?, text("EnemyNext")?);
    Ok(())
}

#[test]
fn a_conflict_is_reported_once() -> Outcome {
    let set = interrupted()?;
    let [_, enemy] = &set.paths;
    fs::write(enemy, text("Theirs")?)?;
    assert_eq!(set.recover().len(), 1);
    assert!(set.recover().is_empty());
    Ok(())
}

#[test]
fn recovery_waits_for_a_document_that_is_still_locked() -> Outcome {
    let set = interrupted()?;
    let files = Failing {
        replace_at: Some(0),
        ..Failing::default()
    };
    let recovered = journal::recover(&files, set.journals.path());
    assert!(matches!(
        recovered.as_slice(),
        [Recovered::Deferred {
            error: StoreError::Denied,
            ..
        }]
    ));
    assert!(matches!(
        set.recover().as_slice(),
        [Recovered::Completed(_)]
    ));
    assert!(set.holds(["PlayerNext", "EnemyNext"])?);
    Ok(())
}

#[test]
fn a_journal_another_editor_is_working_on_is_left_alone() -> Outcome {
    let set = interrupted()?;
    let mut lock = None;
    for entry in fs::read_dir(set.journals.path())? {
        let path = entry?.path();
        if path.extension().is_some_and(|value| value == "fwjournal") {
            let file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(path.with_extension("lock"))?;
            file.try_lock()?;
            lock = Some(file);
        }
    }
    assert!(lock.is_some());
    assert!(set.recover().is_empty());
    assert!(set.holds(["PlayerNext", "Enemy"])?);
    drop(lock);
    assert!(matches!(
        set.recover().as_slice(),
        [Recovered::Completed(_)]
    ));
    Ok(())
}

#[test]
fn a_damaged_journal_is_reported_and_nothing_is_replaced() -> Outcome {
    let set = interrupted()?;
    for entry in fs::read_dir(set.journals.path())? {
        let path = entry?.path();
        if path.extension().is_some_and(|value| value == "fwjournal") {
            fs::write(&path, "frameworks-journal 1\ntorn")?;
        }
    }
    let recovered = set.recover();
    assert!(matches!(recovered.as_slice(), [Recovered::Unreadable(_)]));
    assert!(set.holds(["PlayerNext", "Enemy"])?);
    assert!(set.recover().is_empty());
    Ok(())
}

#[test]
fn a_folder_that_was_never_used_has_nothing_to_recover() -> Outcome {
    let scratch = Scratch::new()?;
    assert!(journal::recover(&Disk, &scratch.file("absent")).is_empty());
    Ok(())
}

#[test]
fn pending_sets_are_seen_without_being_claimed_or_changed() -> Outcome {
    let scratch = Scratch::new()?;
    assert_eq!(journal::pending(&scratch.file("absent")), Ok(false));
    assert_eq!(journal::pending(scratch.path()), Ok(false));
    let set = interrupted()?;
    let names = || -> io::Result<Vec<_>> {
        let listing = fs::read_dir(set.journals.path())?;
        let mut names = listing
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    };
    let before = names()?;
    assert_eq!(journal::pending(set.journals.path()), Ok(true));
    assert_eq!(names()?, before);
    assert!(set.holds(["PlayerNext", "Enemy"])?);
    // A folder that cannot be listed is not one with nothing in it.
    let file = scratch.file("journals");
    fs::write(&file, "")?;
    assert!(journal::pending(&file).is_err());
    Ok(())
}
