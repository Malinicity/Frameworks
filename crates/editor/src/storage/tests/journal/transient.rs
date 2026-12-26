//! Failures that pass: a file that cannot be read for a moment, a write that was
//! stopped. None of them may cost a save or block the next one.

use super::*;
use std::os::unix::fs::PermissionsExt as _;

fn journal_of(set: &Set) -> io::Result<PathBuf> {
    with_extension(set.journals.path(), "fwjournal")
}

fn with_extension(folder: &Path, extension: &str) -> io::Result<PathBuf> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|value| value == extension) {
            return Ok(path);
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// Recovery while `path` cannot be read defers, keeps the record, and finishes
/// the set once it can.
fn waits_for(set: &Set, path: &Path) -> Outcome {
    set_mode(path, 0o000)?;
    let recovered = set.recover();
    set_mode(path, 0o644)?;
    assert!(
        matches!(
            recovered.as_slice(),
            [Recovered::Deferred {
                error: StoreError::Denied,
                ..
            }]
        ),
        "a file that could not be read was judged"
    );
    assert_eq!(set.journals.entries()?, 2, "the name and the record");
    assert!(matches!(
        set.recover().as_slice(),
        [Recovered::Completed(_)]
    ));
    assert!(set.holds(["PlayerNext", "EnemyNext"])?);
    Ok(())
}

#[test]
fn a_record_that_cannot_be_read_now_waits() -> Outcome {
    let set = interrupted()?;
    waits_for(&set, &journal_of(&set)?)
}

#[test]
fn a_staging_file_that_cannot_be_read_now_waits() -> Outcome {
    let set = interrupted()?;
    waits_for(&set, &with_extension(set.documents.path(), "tmp")?)
}

#[test]
fn a_folder_name_that_cannot_be_read_now_waits() -> Outcome {
    let set = interrupted()?;
    waits_for(&set, &set.journals.file("origin"))
}

#[test]
fn a_set_that_stays_unfinished_leaves_no_lock_behind() -> Outcome {
    let set = interrupted()?;
    assert_eq!(set.journals.entries()?, 2, "after the interrupted save");
    let files = Failing {
        replace_at: Some(0),
        ..Failing::default()
    };
    assert_eq!(journal::recover(&files, set.journals.path()).len(), 1);
    assert_eq!(set.journals.entries()?, 2, "after the deferred recovery");
    Ok(())
}

#[test]
fn a_record_that_cannot_be_set_aside_leaves_no_lock_behind() -> Outcome {
    let set = interrupted()?;
    let journal = journal_of(&set)?;
    fs::write(&journal, "torn")?;
    // A folder stands where the record would be renamed to.
    let taken = journal.with_extension("reported");
    fs::create_dir(&taken)?;
    assert!(matches!(
        set.recover().as_slice(),
        [Recovered::Deferred { .. }]
    ));
    assert_eq!(
        set.journals.entries()?,
        3,
        "the name, the record, the folder"
    );
    Ok(())
}

#[test]
fn a_name_left_empty_by_a_stopped_write_does_not_block_later_saves() -> Outcome {
    let set = set()?;
    fs::write(set.journals.file("origin"), "")?;
    let result = set.publish(&Disk)?;
    assert!(matches!(result, SetResult::Committed(_)));
    Ok(())
}

#[test]
fn a_full_disk_while_naming_the_folder_leaves_no_half_written_name() -> Outcome {
    let set = set()?;
    let files = Failing {
        full_origin: true,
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
    assert_eq!(set.journals.entries()?, 0);
    assert!(matches!(set.publish(&Disk)?, SetResult::Committed(_)));
    Ok(())
}

/// The editor names its folder of journals from the environment, not as the
/// filesystem resolves it.
#[test]
fn a_folder_of_journals_can_be_named_as_the_system_gives_it() -> Outcome {
    let set = set()?;
    let plain = Scratch::named("plain")?;
    let result = journal::publish(&Disk, plain.path(), &set.changes()?);
    assert!(matches!(result, SetResult::Committed(_)));
    Ok(())
}
