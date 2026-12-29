//! What stays and what goes of the earlier libraries of a project.

use super::{Outcome, SOURCES, fresh, generation, made, offered};
use crate::install::prune::prune;
use crate::install::{OWNED, install};
use crate::manifest::{self, library_name};
use crate::store::Profile;
use std::fs::{self, File, Permissions};
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

/// The version folders of the project, by the number of their library.
fn versions(project: &Path) -> io::Result<Vec<u64>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(project.join(OWNED))? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        found.extend(
            name.split_once('-')
                .and_then(|(_, number)| number.parse::<u64>().ok()),
        );
    }
    found.sort_unstable();
    Ok(found)
}

/// A project with `count` releases installed one after another.
fn installed(name: &str, count: u64) -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error>> {
    let root = fresh(name)?;
    let (store, project) = (root.join("store"), root.join("project"));
    for number in 1..=count {
        let bytes = ["library ", &number.to_string()].concat();
        install(&generation(&store, number, bytes.as_bytes())?, &project)?;
    }
    Ok((root, project))
}

/// A version folder as an earlier installation left it.
fn left(project: &Path, number: u64) -> io::Result<PathBuf> {
    let name = [manifest::hex(number), "-".into(), number.to_string()].concat();
    let folder = project.join(OWNED).join(name);
    fs::create_dir(&folder)?;
    fs::write(folder.join(library_name(number)), "old library")?;
    Ok(folder)
}

#[test]
fn only_the_installed_library_and_the_one_before_it_stay() -> Outcome {
    let (_, project) = installed("pruned", 5)?;
    assert_eq!(versions(&project)?, [4, 5]);
    for kept in ["owner", "state/record", "frameworks_game.gdextension"] {
        assert!(project.join(OWNED).join(kept).is_file(), "{kept}");
    }
    Ok(())
}

#[test]
fn a_library_the_descriptor_still_names_stays_however_old() -> Outcome {
    let root = fresh("pruned-named")?;
    let (store, project) = (root.join("store"), root.join("project"));
    let debug = made(&store, 1, b"debug", Profile::Debug, SOURCES)?;
    install(&debug, &project)?;
    for number in 2..=5 {
        let bytes = ["release ", &number.to_string()].concat();
        install(&generation(&store, number, bytes.as_bytes())?, &project)?;
    }
    assert_eq!(offered(&project)[1], Some(library_name(1)));
    assert_eq!(versions(&project)?, [1, 4, 5]);
    Ok(())
}

#[test]
fn a_library_a_program_holds_stays_for_a_later_time() -> Outcome {
    let (_, project) = installed("pruned-held", 2)?;
    let folder = left(&project, 0)?;
    let holder = File::open(folder.join(library_name(0)))?;
    holder.lock_shared()?;
    prune(&project)?;
    assert_eq!(versions(&project)?, [0, 1, 2]);
    drop(holder);
    prune(&project)?;
    assert_eq!(versions(&project)?, [1, 2]);
    Ok(())
}

#[test]
fn only_what_was_put_there_is_removed_and_never_through_a_link() -> Outcome {
    let (root, project) = installed("pruned-foreign", 2)?;
    // Numbers below the installed ones: none of these is among the last.
    let copied = left(&project, 0)?;
    fs::write(copied.join(["~", &library_name(0)].concat()), "copy")?;
    let owned = project.join(OWNED);
    let noted = owned.join("00000000000000aa-0");
    fs::create_dir(&noted)?;
    fs::write(noted.join(library_name(0)), "old library")?;
    fs::write(noted.join("notes.txt"), "mine")?;
    let outside = root.join("outside.so");
    fs::write(&outside, "elsewhere")?;
    let linked = owned.join("00000000000000bb-0");
    fs::create_dir(&linked)?;
    symlink(&outside, linked.join(library_name(0)))?;
    let empty = owned.join("00000000000000cc-0");
    fs::create_dir(&empty)?;
    prune(&project)?;
    assert!(!copied.exists());
    assert_eq!(fs::read(noted.join("notes.txt"))?, b"mine");
    assert!(noted.join(library_name(0)).is_file());
    assert!(linked.join(library_name(0)).is_symlink());
    assert_eq!(fs::read(&outside)?, b"elsewhere");
    assert!(empty.is_dir());
    Ok(())
}

#[test]
fn nothing_goes_from_a_tree_that_is_not_wholly_known() -> Outcome {
    let (root, project) = installed("pruned-unknown", 2)?;
    let folder = left(&project, 0)?;
    let owned = project.join(OWNED);
    let elsewhere = root.join("elsewhere");
    fs::create_dir(&elsewhere)?;
    fs::write(elsewhere.join(library_name(0)), "not ours")?;
    // A link named as a version, then a folder that is not named as one.
    let link = owned.join("00000000000000dd-0");
    symlink(&elsewhere, &link)?;
    assert!(prune(&project).is_err());
    fs::remove_file(&link)?;
    let other = owned.join("backup");
    fs::create_dir(&other)?;
    assert!(prune(&project).is_err());
    fs::remove_dir(&other)?;
    fs::write(owned.join("owner"), "someone else")?;
    assert!(prune(&project).is_err());
    assert!(folder.join(library_name(0)).is_file());
    assert!(elsewhere.join(library_name(0)).is_file());
    Ok(())
}

#[test]
fn nothing_goes_while_a_change_is_still_to_be_settled() -> Outcome {
    let (_, project) = installed("pruned-pending", 2)?;
    left(&project, 0)?;
    for pending in ["journal", "list.displaced"] {
        let file = project.join(OWNED).join("state").join(pending);
        fs::write(&file, "pending")?;
        prune(&project)?;
        assert_eq!(versions(&project)?, [0, 1, 2], "{pending}");
        fs::remove_file(file)?;
    }
    prune(&project)?;
    assert_eq!(versions(&project)?, [1, 2]);
    Ok(())
}

#[test]
fn a_folder_that_cannot_be_removed_is_told_and_the_installation_stands() -> Outcome {
    let (root, project) = installed("pruned-refused", 2)?;
    let stuck = left(&project, 0)?;
    fs::set_permissions(&stuck, Permissions::from_mode(0o500))?;
    let next = generation(&root.join("store"), 3, b"third library")?;
    let outcome = install(&next, &project);
    let told = prune(&project);
    fs::set_permissions(&stuck, Permissions::from_mode(0o700))?;
    assert_eq!(fs::read(outcome?)?, b"third library");
    assert!(told.is_err_and(|error| error.to_string().contains(&library_name(0))));
    // The one that could not go did not keep the others.
    assert_eq!(versions(&project)?, [0, 2, 3]);
    prune(&project)?;
    assert_eq!(versions(&project)?, [2, 3]);
    Ok(())
}
