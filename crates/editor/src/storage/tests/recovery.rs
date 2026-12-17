//! Recovery of journals that cannot be trusted: forged, foreign, unlistable or too many.

use super::*;
use crate::storage::journal::{self, Recovered};

/// A journal as this editor writes them, checksum included, for paths of the
/// test's choosing.
fn forge(folder: &Path, path: &Path, staged: &Path, before: &[u8], after: &[u8]) -> Outcome {
    let mut text = String::from("frameworks-journal 1");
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
fn a_forged_journal_in_the_expected_form_is_the_control() -> Outcome {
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
