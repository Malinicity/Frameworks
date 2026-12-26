//! What another writer does while an installation works. Nothing on this system
//! stops it, so the installation looks for it and refuses instead of writing
//! over what it did.

use super::{Outcome, fresh, generation};
use crate::install::{Project, install, install_with, publish_locked};
use crate::paths;
use crate::store::Generation;
use std::fs::{self, File};
use std::io::Read;
use std::path::PathBuf;

use super::Step;

/// An installed project with another generation ready for it.
fn installed(name: &str) -> Result<(PathBuf, Generation), Box<dyn std::error::Error>> {
    let root = fresh(name)?;
    let project = root.join("project");
    let store = root.join("store");
    let first = generation(&store, 1, b"first library")?;
    let second = generation(&store, 2, b"second library")?;
    fs::create_dir_all(project.join(".godot"))?;
    install(&first, &project)?;
    Ok((project, second))
}

#[test]
fn a_file_another_keeps_open_is_replaced_and_still_read_as_it_was() -> Outcome {
    let (project, second) = installed("held-record")?;
    let record = project.join("frameworks_generated/state/record");
    let before = fs::read(&record)?;
    let mut holder = File::open(&record)?;
    let installed = install(&second, &project)?;
    assert_eq!(fs::read(installed)?, b"second library");
    assert_ne!(fs::read(&record)?, before);
    let mut held = Vec::new();
    holder.read_to_end(&mut held)?;
    assert_eq!(held, before);
    Ok(())
}

#[test]
fn a_change_made_by_another_is_not_written_over() -> Outcome {
    let root = fresh("held-changed")?;
    let file = root.join("file");
    fs::write(&file, b"theirs")?;
    let refused = paths::replace(&file, &root, Some(b"before"), Some(b"ours"));
    assert!(refused.is_err_and(|error| error.to_string().contains("changed by someone else")));
    assert_eq!(fs::read(&file)?, b"theirs");
    Ok(())
}

#[test]
fn a_write_into_the_displaced_list_is_told_and_keeps_its_bytes() -> Outcome {
    let root = fresh("held-list")?;
    let project = root.join("project");
    let built = generation(&root.join("store"), 1, b"library")?;
    fs::create_dir_all(project.join(".godot"))?;
    let list = project.join(".godot/extension_list.cfg");
    fs::write(&list, "res://mine.gdextension\n")?;
    // As a writer that had the list open and still writes to the file it was.
    let theirs = b"res://theirs.gdextension\n";
    let displaced = project.join("frameworks_generated/state/list.displaced");
    let refused = install_with(&built, &project, &|step| {
        if step == Step::ListMoved {
            fs::write(&displaced, theirs)?;
        }
        Ok(())
    });
    assert!(refused.is_err_and(|error| error.to_string().contains("changed externally")));
    assert_eq!(fs::read(&list)?, theirs);
    Ok(())
}

#[test]
fn a_project_changed_while_it_was_published_is_told() -> Outcome {
    let root = fresh("held-project")?;
    let game = root.join("game");
    fs::create_dir(&game)?;
    let settings = game.join("project.godot");
    fs::write(&settings, "config_version=5\n")?;
    let chosen = Project::capture(&game)?;
    let built = generation(&root.join("store"), 1, b"library")?;
    let refused = publish_locked(&built, chosen.dir(), Some(&chosen), &|step| {
        if step == Step::Library {
            fs::write(&settings, "config_version=5\nchanged=true\n")?;
        }
        Ok(())
    });
    assert!(refused.is_err_and(|error| error.to_string().contains("project changed")));
    Ok(())
}
