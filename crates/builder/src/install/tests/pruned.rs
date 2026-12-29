//! What stays and what goes of the earlier libraries of a project.

use super::{Outcome, SOURCES, fresh, generation, made, offered};
use crate::install::prune::prune;
use crate::install::transaction::Step;
use crate::install::{OWNED, install, install_with};
use crate::manifest::{self, library_name};
use crate::store::Profile;
use std::fs::{self, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A link to a folder that needs no privilege, as a junction is.
fn junction(at: &Path, to: &Path) -> Outcome {
    let windows = |path: &Path| path.to_string_lossy().replace('/', "\\");
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(windows(at))
        .arg(windows(to))
        .output()?;
    assert!(made.status.success(), "the junction could not be made");
    Ok(())
}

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
    // As the store holds one: reading and writing are shared, removing is not.
    let holder = OpenOptions::new()
        .read(true)
        .share_mode(1 | 2)
        .open(folder.join(library_name(0)))?;
    prune(&project)?;
    assert_eq!(versions(&project)?, [0, 1, 2]);
    drop(holder);
    prune(&project)?;
    assert_eq!(versions(&project)?, [1, 2]);
    Ok(())
}

/// What tells a run of these tests to be the program that has a library loaded.
const LOADED: &str = "FRAMEWORKS_LOADED_LIBRARY";

/// The process the test below starts. Run with no order, it does nothing.
#[test]
fn a_program_that_is_to_stay_loaded() -> io::Result<()> {
    if std::env::var_os(LOADED).is_some() {
        io::stdin().read_to_end(&mut Vec::new())?;
    }
    Ok(())
}

#[test]
fn a_library_or_a_copy_a_program_has_loaded_keeps_the_whole_folder() -> Outcome {
    let (_, project) = installed("pruned-loaded", 2)?;
    let folder = left(&project, 0)?;
    let library = folder.join(library_name(0));
    let copy = folder.join(["~", &library_name(0)].concat());
    for (loaded, other) in [(&library, &copy), (&copy, &library)] {
        // The system maps a program it runs as it maps a library it loads.
        fs::copy(std::env::current_exe()?, loaded)?;
        fs::write(other, "old library")?;
        let mut running = Command::new(loaded)
            .args([
                "--exact",
                "install::tests::pruned::a_program_that_is_to_stay_loaded",
            ])
            .env(LOADED, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        let pruned = prune(&project);
        drop(running.stdin.take());
        running.wait()?;
        pruned?;
        assert!(library.is_file() && copy.is_file(), "{loaded:?}");
    }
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
    let outside = root.join("outside");
    fs::create_dir(&outside)?;
    fs::write(outside.join("file"), "elsewhere")?;
    let linked = owned.join("00000000000000bb-0");
    fs::create_dir(&linked)?;
    junction(&linked.join(library_name(0)), &outside)?;
    let empty = owned.join("00000000000000cc-0");
    fs::create_dir(&empty)?;
    prune(&project)?;
    assert!(!copied.exists());
    assert_eq!(fs::read(noted.join("notes.txt"))?, b"mine");
    assert!(noted.join(library_name(0)).is_file());
    assert!(linked.join(library_name(0)).is_symlink());
    assert_eq!(fs::read(outside.join("file"))?, b"elsewhere");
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
    junction(&link, &elsewhere)?;
    assert!(prune(&project).is_err());
    fs::remove_dir(&link)?;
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

/// Holds a folder as a terminal that sits in it does: it cannot be removed.
fn sat_in(folder: &Path) -> io::Result<fs::File> {
    /// What opening a folder takes.
    const FOLDER: u32 = 0x0200_0000;
    OpenOptions::new()
        .read(true)
        .share_mode(1 | 2)
        .custom_flags(FOLDER)
        .open(folder)
}

#[test]
fn a_library_is_installed_again_in_the_folder_its_removal_left_empty() -> Outcome {
    let root = fresh("pruned-emptied")?;
    let (store, project) = (root.join("store"), root.join("project"));
    let first = generation(&store, 1, b"first library")?;
    let installed = install(&first, &project)?;
    let folder = installed.parent().ok_or("no folder")?.to_path_buf();
    install(&generation(&store, 2, b"second library")?, &project)?;
    let terminal = sat_in(&folder)?;
    install(&generation(&store, 3, b"third library")?, &project)?;
    assert_eq!(fs::read_dir(&folder)?.count(), 0);
    let cut = |step| match step {
        Step::VersionReady => Err(io::Error::other("cut")),
        _ => Ok(()),
    };
    assert!(install_with(&first, &project, &cut).is_err());
    assert_eq!(install(&first, &project)?, installed);
    assert_eq!(fs::read(&installed)?, b"first library");
    drop(terminal);
    Ok(())
}

#[test]
fn the_symbols_the_engine_copied_go_with_their_library() -> Outcome {
    let (_, project) = installed("pruned-symbols", 2)?;
    let folder = left(&project, 0)?;
    let symbols = folder.join("~frameworks_game_0_999.pdb");
    fs::write(folder.join("~frameworks_game_0_0.pdb"), "symbols")?;
    fs::write(&symbols, "symbols")?;
    // As a debugger holds them.
    let debugger = OpenOptions::new().read(true).share_mode(1).open(&symbols)?;
    prune(&project)?;
    assert_eq!(fs::read_dir(&folder)?.count(), 3);
    drop(debugger);
    // Names the engine does not make keep the folder.
    for other in [
        "~frameworks_game_0_1000.pdb",
        "~frameworks_game_0_01.pdb",
        "~frameworks_game_0_.pdb",
        "~frameworks_game_0.pdb",
        "frameworks_game_0_0.pdb",
        "~frameworks_game_1_0.pdb",
    ] {
        let added = folder.join(other);
        fs::write(&added, "mine")?;
        prune(&project)?;
        assert_eq!(fs::read_dir(&folder)?.count(), 4, "{other}");
        fs::remove_file(added)?;
    }
    prune(&project)?;
    assert!(!folder.exists());
    Ok(())
}

#[test]
fn a_folder_that_cannot_be_removed_is_told_and_the_installation_stands() -> Outcome {
    let (root, project) = installed("pruned-refused", 2)?;
    let stuck = left(&project, 0)?;
    // A read-only file is one the system removes for nobody.
    let library = stuck.join(library_name(0));
    let writable = fs::metadata(&library)?.permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    fs::set_permissions(&library, read_only)?;
    let next = generation(&root.join("store"), 3, b"third library")?;
    let outcome = install(&next, &project);
    let told = prune(&project);
    fs::set_permissions(&library, writable)?;
    assert_eq!(fs::read(outcome?)?, b"third library");
    assert!(told.is_err_and(|error| error.to_string().contains(&library_name(0))));
    // The one that could not go did not keep the others.
    assert_eq!(versions(&project)?, [0, 2, 3]);
    prune(&project)?;
    assert_eq!(versions(&project)?, [2, 3]);
    Ok(())
}
