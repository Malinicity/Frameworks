//! Recovery of journals that cannot be trusted: forged, foreign, unlistable or too many.

use super::*;
use crate::storage::journal::{self, Recovered};

/// A journal as this editor writes them for `folder`, origin and checksum
/// included, for paths of the test's choosing.
fn forge(folder: &Path, path: &Path, staged: &Path, before: &[u8], after: &[u8]) -> Outcome {
    let origin = journal::origin(&Disk, folder).map_err(Failure)?;
    forge_as(Some(&origin), folder, path, staged, before, after)
}

/// The same, naming `origin` as the folder it was written for, or none, as
/// the builds that did not name it.
pub(crate) fn forge_as(
    origin: Option<&str>,
    folder: &Path,
    path: &Path,
    staged: &Path,
    before: &[u8],
    after: &[u8],
) -> Outcome {
    let mut text = String::from(if origin.is_some() {
        "frameworks-journal 2"
    } else {
        "frameworks-journal 1"
    });
    if let Some(origin) = origin {
        text.push_str("\norigin ");
        text.push_str(origin);
    }
    for name in [path, staged] {
        text.push('\n');
        text.push_str(name.to_str().ok_or("the path is not text")?);
    }
    for base in [Base::of(before), Base::of(after)] {
        for value in [base.length, base.hash] {
            text.push('\n');
            text.push_str(&value.to_string());
        }
    }
    text.push('\n');
    let checksum = Base::of(text.as_bytes()).hash;
    text.push_str("checksum ");
    text.push_str(&checksum.to_string());
    fs::write(folder.join("1.fwjournal"), text)?;
    Ok(())
}

/// A journal that asks for `staged` to replace `path` is not acted on.
fn refuses(path: &Path, staged: &Path, before: &[u8], after: &[u8]) -> Outcome {
    let journals = Scratch::new()?;
    fs::write(path, before)?;
    fs::write(staged, after)?;
    forge(journals.path(), path, staged, before, after)?;
    let recovered = journal::recover(&Disk, journals.path());
    assert_eq!(fs::read(path)?, before, "the destination was replaced");
    assert_eq!(fs::read(staged)?, after, "the named source was consumed");
    assert_eq!(recovered.len(), 1, "the journal was not reported");
    assert!(journal::recover(&Disk, journals.path()).is_empty());
    Ok(())
}

#[test]
fn a_record_that_names_its_folder_and_describes_a_save_is_completed() -> Outcome {
    let folder = Scratch::new()?;
    let journals = Scratch::new()?;
    let path = folder.file("player.fwdoc");
    let staged = folder.file(".player.fwdoc.7.tmp");
    let (before, after) = (text("Player")?, text("PlayerNext")?);
    fs::write(&path, &before)?;
    fs::write(&staged, &after)?;
    forge(
        journals.path(),
        &path,
        &staged,
        before.as_bytes(),
        after.as_bytes(),
    )?;
    let recovered = journal::recover(&Disk, journals.path());
    assert!(matches!(recovered.as_slice(), [Recovered::Completed(_)]));
    assert_eq!(fs::read_to_string(&path)?, after);
    Ok(())
}

#[test]
fn a_journal_cannot_consume_a_file_that_is_not_its_staging_file() -> Outcome {
    let folder = Scratch::new()?;
    let (before, after) = (text("Player")?, text("Other")?);
    let path = folder.file("player.fwdoc");
    refuses(
        &path,
        &folder.file("other.fwdoc"),
        before.as_bytes(),
        after.as_bytes(),
    )
}

#[test]
fn a_journal_cannot_take_a_staging_file_from_another_folder() -> Outcome {
    let folder = Scratch::new()?;
    let elsewhere = Scratch::new()?;
    let (before, after) = (text("Player")?, text("PlayerNext")?);
    let path = folder.file("player.fwdoc");
    let staged = elsewhere.file(".player.fwdoc.7.tmp");
    refuses(&path, &staged, before.as_bytes(), after.as_bytes())
}

#[test]
fn a_journal_cannot_take_the_staging_file_of_another_document() -> Outcome {
    let folder = Scratch::new()?;
    let (before, after) = (text("Player")?, text("EnemyNext")?);
    let path = folder.file("player.fwdoc");
    let staged = folder.file(".enemy.fwdoc.7.tmp");
    refuses(&path, &staged, before.as_bytes(), after.as_bytes())
}

#[test]
fn a_journal_cannot_replace_a_file_that_is_not_a_document() -> Outcome {
    let folder = Scratch::new()?;
    let after = text("PlayerNext")?;
    let path = folder.file("notes.txt");
    let staged = folder.file(".notes.txt.7.tmp");
    refuses(&path, &staged, b"shopping list", after.as_bytes())
}

#[test]
fn a_journal_cannot_publish_bytes_that_are_not_a_document() -> Outcome {
    let folder = Scratch::new()?;
    let before = text("Player")?;
    let path = folder.file("player.fwdoc");
    let staged = folder.file(".player.fwdoc.7.tmp");
    refuses(&path, &staged, before.as_bytes(), b"#!/bin/sh")
}

#[test]
fn a_journal_cannot_name_a_destination_through_parent_folders() -> Outcome {
    let folder = Scratch::new()?;
    fs::create_dir(folder.file("inner"))?;
    let (before, after) = (text("Player")?, text("PlayerNext")?);
    let spelled = |name: &str| {
        let mut text = display(folder.path());
        text.push_str("\\inner\\..\\");
        text.push_str(name);
        PathBuf::from(text)
    };
    let path = spelled("player.fwdoc");
    let staged = spelled(".player.fwdoc.7.tmp");
    refuses(&path, &staged, before.as_bytes(), after.as_bytes())
}

#[test]
fn a_journal_folder_that_cannot_be_listed_is_reported() -> Outcome {
    let scratch = Scratch::new()?;
    let folder = scratch.file("journals");
    fs::write(&folder, "a file where the folder should be")?;
    assert_eq!(journal::recover(&Disk, &folder).len(), 1);
    Ok(())
}

#[test]
fn journals_beyond_the_scan_limit_are_reported() -> Outcome {
    let scratch = Scratch::new()?;
    for index in 0..70_u32 {
        let mut name = index.to_string();
        name.push_str(".fwjournal");
        fs::write(scratch.file(&name), "torn")?;
    }
    let first = journal::recover(&Disk, scratch.path());
    assert_eq!(
        first.len(),
        65,
        "64 journals and the word about the other 6"
    );
    let second = journal::recover(&Disk, scratch.path());
    assert_eq!(second.len(), 6);
    Ok(())
}

/// Structurally perfect, and not proof of anything: a journal found in
/// `journals` that does not carry the origin of that folder is not acted on,
/// is put in front of the user and leaves every file as it was.
struct Unproven {
    _folder: Scratch,
    journals: Scratch,
    journal: PathBuf,
    seal: Base,
    path: PathBuf,
    staged: PathBuf,
    before: String,
    after: String,
}

fn unproven_set(origin: Option<&str>) -> Result<Unproven, Box<dyn std::error::Error>> {
    let folder = Scratch::new()?;
    let journals = Scratch::new()?;
    // The folder has an origin of its own, as it has once a set was saved in it.
    journal::origin(&Disk, journals.path()).map_err(Failure)?;
    let path = folder.file("player.fwdoc");
    let staged = folder.file(".player.fwdoc.7.tmp");
    let (before, after) = (text("Player")?, text("PlayerNext")?);
    fs::write(&path, &before)?;
    fs::write(&staged, &after)?;
    forge_as(
        origin,
        journals.path(),
        &path,
        &staged,
        before.as_bytes(),
        after.as_bytes(),
    )?;
    let recovered = journal::recover(&Disk, journals.path());
    let [
        Recovered::Unproven {
            journal,
            files,
            seal,
        },
    ] = recovered.as_slice()
    else {
        return Err("the record was not put in front of the user".into());
    };
    assert_eq!(
        files,
        std::slice::from_ref(&path),
        "what it would replace was not said"
    );
    assert_eq!(
        fs::read_to_string(&path)?,
        before,
        "the document was replaced"
    );
    assert_eq!(
        fs::read_to_string(&staged)?,
        after,
        "the staged content was lost"
    );
    // Nothing decided: it is asked again, and nothing was lost meanwhile.
    assert_eq!(journal::recover(&Disk, journals.path()).len(), 1);
    assert!(journal.exists());
    let journal = journal.clone();
    Ok(Unproven {
        _folder: folder,
        journals,
        journal,
        seal: *seal,
        path,
        staged,
        before,
        after,
    })
}

fn unproven(origin: Option<&str>) -> Outcome {
    unproven_set(origin)?;
    Ok(())
}

#[test]
fn an_unproven_record_replaces_files_once_the_user_says_so() -> Outcome {
    let held = unproven_set(None)?;
    let done = journal::adopt(&Disk, held.journals.path(), &held.journal, held.seal);
    assert!(matches!(done, Recovered::Adopted(files) if files == [held.path.clone()]));
    assert_eq!(fs::read_to_string(&held.path)?, held.after);
    assert!(!held.staged.exists() && !held.journal.exists());
    assert!(journal::recover(&Disk, held.journals.path()).is_empty());
    Ok(())
}

#[test]
fn what_the_user_allowed_is_still_checked_against_the_files() -> Outcome {
    let held = unproven_set(None)?;
    fs::write(&held.path, text("EditedSince")?)?;
    let done = journal::adopt(&Disk, held.journals.path(), &held.journal, held.seal);
    assert!(matches!(done, Recovered::Conflicted { .. }));
    assert_eq!(fs::read_to_string(&held.path)?, text("EditedSince")?);
    Ok(())
}

#[test]
fn a_decision_cannot_name_a_file_outside_the_folder_of_journals() -> Outcome {
    let held = unproven_set(None)?;
    let elsewhere = held.path.with_file_name("9.fwjournal");
    fs::copy(&held.journal, &elsewhere)?;
    let done = journal::adopt(&Disk, held.journals.path(), &elsewhere, held.seal);
    assert!(matches!(done, Recovered::Foreign(_)));
    assert_eq!(fs::read_to_string(&held.path)?, held.before);
    assert!(journal::decline(held.journals.path(), &elsewhere).is_err());
    assert!(elsewhere.exists());
    Ok(())
}

#[test]
fn an_allowance_covers_only_the_record_that_was_shown() -> Outcome {
    let held = unproven_set(None)?;
    // While the question was open the record was rewritten to ask for
    // something else, as perfect as the first.
    let other = text("SomethingElse")?;
    fs::write(&held.staged, &other)?;
    forge_as(
        None,
        held.journals.path(),
        &held.path,
        &held.staged,
        held.before.as_bytes(),
        other.as_bytes(),
    )?;
    let asked = journal::adopt(&Disk, held.journals.path(), &held.journal, held.seal);
    let Recovered::Unproven { seal, files, .. } = asked else {
        return Err("a record that was not shown was acted on".into());
    };
    assert_ne!(seal, held.seal, "the new record was given the old seal");
    assert_eq!(files, std::slice::from_ref(&held.path));
    assert_eq!(fs::read_to_string(&held.path)?, held.before);
    assert!(held.journal.exists(), "the record was not kept to be asked");
    // Allowing what is now shown is a decision of its own.
    let done = journal::adopt(&Disk, held.journals.path(), &held.journal, seal);
    assert!(matches!(done, Recovered::Adopted(_)));
    assert_eq!(fs::read_to_string(&held.path)?, other);
    Ok(())
}

#[test]
fn a_record_damaged_after_it_was_shown_is_not_acted_on() -> Outcome {
    let held = unproven_set(None)?;
    fs::write(&held.journal, "frameworks-journal 1\ngarbage")?;
    let done = journal::adopt(&Disk, held.journals.path(), &held.journal, held.seal);
    assert!(matches!(done, Recovered::Unreadable(_)));
    assert_eq!(fs::read_to_string(&held.path)?, held.before);
    assert_eq!(fs::read_to_string(&held.staged)?, held.after);
    Ok(())
}

#[test]
fn an_unproven_record_set_aside_is_not_asked_again_and_replaces_nothing() -> Outcome {
    let held = unproven_set(None)?;
    journal::decline(held.journals.path(), &held.journal).map_err(Failure)?;
    assert!(journal::recover(&Disk, held.journals.path()).is_empty());
    assert_eq!(fs::read_to_string(&held.path)?, held.before);
    assert_eq!(fs::read_to_string(&held.staged)?, held.after);
    assert!(held.journal.with_extension("reported").exists());
    Ok(())
}

#[test]
fn a_record_that_names_no_folder_is_never_acted_on() -> Outcome {
    unproven(None)
}

#[test]
fn a_record_written_for_another_folder_is_never_acted_on() -> Outcome {
    unproven(Some("1-2"))
}

#[test]
fn a_folder_without_an_origin_completes_nothing() -> Outcome {
    // Nothing was ever saved through this folder, so nothing in it is ours.
    let folder = Scratch::new()?;
    let journals = Scratch::new()?;
    let path = folder.file("player.fwdoc");
    let staged = folder.file(".player.fwdoc.7.tmp");
    let (before, after) = (text("Player")?, text("PlayerNext")?);
    fs::write(&path, &before)?;
    fs::write(&staged, &after)?;
    forge_as(
        Some("1-2"),
        journals.path(),
        &path,
        &staged,
        before.as_bytes(),
        after.as_bytes(),
    )?;
    let recovered = journal::recover(&Disk, journals.path());
    assert!(matches!(recovered.as_slice(), [Recovered::Unproven { .. }]));
    assert_eq!(fs::read_to_string(&path)?, before);
    Ok(())
}

#[test]
fn every_save_of_a_set_names_the_folder_it_was_written_for() -> Outcome {
    let journals = Scratch::new()?;
    let first = journal::origin(&Disk, journals.path()).map_err(Failure)?;
    assert_eq!(
        journal::origin(&Disk, journals.path()).map_err(Failure)?,
        first
    );
    fs::write(journals.file("origin"), "not a name")?;
    assert!(journal::origin(&Disk, journals.path()).is_err());
    Ok(())
}

#[test]
fn a_record_whose_destination_is_not_a_document_removes_nothing() -> Outcome {
    // The destination already holds what the record says it will hold, so it
    // looks published and its staging file looks leftover.
    let folder = Scratch::new()?;
    let journals = Scratch::new()?;
    let path = folder.file("player.fwdoc");
    let staged = folder.file(".player.fwdoc.7.tmp");
    let (before, after) = (text("Player")?, "not a document at all");
    fs::write(&path, after)?;
    fs::write(&staged, "work that is not published")?;
    forge(
        journals.path(),
        &path,
        &staged,
        before.as_bytes(),
        after.as_bytes(),
    )?;
    journal::recover(&Disk, journals.path());
    assert_eq!(fs::read_to_string(&staged)?, "work that is not published");
    assert_eq!(fs::read_to_string(&path)?, after);
    Ok(())
}
