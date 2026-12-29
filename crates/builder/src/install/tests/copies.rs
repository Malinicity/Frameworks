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
    let copy = version.join("~frameworks_game_1.dll");
    fs::write(&copy, b"first library")?;
    assert_eq!(install(&first, &project)?, installed);
    assert_eq!(fs::read(&copy)?, b"first library");

    // Anything else there is still not overwritten nor taken for ours.
    for other in ["notes.txt", "~other.dll"] {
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

#[test]
fn a_copy_the_engine_made_of_the_symbols_does_not_stop_an_installation() -> Outcome {
    let root = fresh("engine-symbols")?;
    let project = root.join("project");
    let first = generation(&root.join("store"), 1, b"first library")?;
    let installed = install(&first, &project)?;
    let version = installed.parent().ok_or("no folder")?;
    let symbols = version.join("~frameworks_game_1_0.pdb");
    fs::write(&symbols, b"symbols")?;
    assert_eq!(install(&first, &project)?, installed);
    assert_eq!(fs::read(&symbols)?, b"symbols");

    for other in ["~frameworks_game_1.pdb", "~frameworks_game_1_1000.pdb"] {
        let added = version.join(other);
        fs::write(&added, "mine")?;
        assert!(install(&first, &project).is_err(), "{other}");
        fs::remove_file(added)?;
    }
    Ok(())
}
