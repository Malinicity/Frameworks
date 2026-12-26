//! Godot loads a library in its editor from a copy it writes beside it, keeps
//! while it runs and leaves behind when it is ended.

use super::{Outcome, fresh, generation};
use crate::install::install;
use std::fs;

#[test]
fn a_copy_the_engine_made_of_the_library_does_not_stop_an_installation() -> Outcome {
    let root = fresh("engine-copy")?;
    let project = root.join("project");
    let first = generation(&root.join("store"), 1, b"first library")?;
    fs::create_dir_all(project.join(".godot"))?;
    let installed = install(&first, &project)?;
    let version = installed.parent().ok_or("no folder")?;
    let copy = version.join("~libframeworks_game_1.so");
    fs::write(&copy, b"first library")?;
    assert_eq!(install(&first, &project)?, installed);
    assert_eq!(fs::read(&copy)?, b"first library");

    // Anything else there is still not overwritten nor taken for ours.
    for other in ["notes.txt", "~other.so"] {
        let added = version.join(other);
        fs::write(&added, "mine")?;
        assert!(install(&first, &project).is_err(), "{other}");
        fs::remove_file(added)?;
    }
    // A copy does not stand in for the library.
    fs::remove_file(&installed)?;
    assert!(install(&first, &project).is_err());
    Ok(())
}
