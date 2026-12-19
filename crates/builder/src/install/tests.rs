//! The installer's registration, and its recovery from a cut at every step.

use super::transaction::Step;
use super::{RESOURCE, extension_text, install, install_with, registered};
use crate::manifest::{self, Manifest, Part};
use crate::store::{Generation, Profile};
use std::cell::Cell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

type Outcome = Result<(), Box<dyn std::error::Error>>;

const STEPS: [Step; 6] = [
    Step::Journal,
    Step::VersionReady,
    Step::Library,
    Step::Descriptor,
    Step::List,
    Step::Record,
];

fn fresh(name: &str) -> io::Result<PathBuf> {
    let base = std::env::temp_dir().join(["frameworks-install-", name].concat());
    loop {
        let root = crate::paths::sibling(&base)?;
        match fs::create_dir(&root) {
            // Left by an ended process that had this process id.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            made => return made.map(|()| root),
        }
    }
}

/// A directory shaped like a published generation, without a compiler.
fn generation(store: &Path, number: u64, bytes: &[u8]) -> io::Result<Generation> {
    let directory = store.join(number.to_string());
    fs::create_dir_all(&directory)?;
    let name = manifest::library_name(number);
    fs::write(directory.join(&name), bytes)?;
    let description = Manifest {
        number,
        identity: String::from("0123456789abcdef"),
        engine: String::from("0123456789abcdef"),
        api: String::from("0123456789abcdef"),
        profile: Profile::Release,
        library: Part::of(&directory, name)?,
        symbols: None,
    };
    fs::write(directory.join(manifest::FILE), description.text())?;
    Generation::read_verified(directory, number)
}

/// What the project says it loads: the descriptor and the list.
fn state(project: &Path) -> (Option<String>, Option<String>) {
    let read = |path: PathBuf| fs::read_to_string(path).ok();
    (
        read(project.join("frameworks_generated/frameworks_game.gdextension")),
        read(project.join(".godot/extension_list.cfg")),
    )
}

#[test]
fn registration_keeps_foreign_lines_and_their_endings_and_happens_once() -> Outcome {
    let once = registered(b"res://other.gdextension")?;
    assert_eq!(
        once,
        ["res://other.gdextension\n", RESOURCE, "\n"]
            .concat()
            .into_bytes()
    );
    assert_eq!(registered(&once)?, once);
    let windows = registered(b"res://other.gdextension\r\n")?;
    assert_eq!(
        windows,
        ["res://other.gdextension\r\n", RESOURCE, "\r\n"]
            .concat()
            .into_bytes()
    );
    let upper = RESOURCE.to_uppercase();
    for refused in [
        "res://frameworks_game.gdextension\n".as_bytes(),
        upper.as_bytes(),
        [RESOURCE, "\n", RESOURCE, "\n"].concat().as_bytes(),
        &[0xff, 0xfe],
    ] {
        assert!(registered(refused).is_err(), "{refused:?} was accepted");
    }
    Ok(())
}

#[test]
fn a_cut_after_any_publication_is_repaired_by_the_next_installation() -> Outcome {
    for (at, step) in STEPS.iter().enumerate() {
        let root = fresh(&["cut-", &at.to_string()].concat())?;
        let store = root.join("store");
        let project = root.join("project");
        let first = generation(&store, 1, b"first library")?;
        let second = generation(&store, 2, b"second library")?;
        fs::create_dir_all(project.join(".godot"))?;
        fs::write(
            project.join(".godot/extension_list.cfg"),
            "res://other.gdextension\r\n",
        )?;
        install(&first, &project)?;
        let before = state(&project);

        let cut = |now: Step| {
            if now == *step {
                Err(io::Error::other("cut"))
            } else {
                Ok(())
            }
        };
        assert!(install_with(&second, &project, &cut).is_err(), "{step:?}");
        // Recovery leaves one of the two whole installations, twice over.
        let again = install(&first, &project)?;
        assert_eq!(fs::read(again)?, b"first library", "{step:?}");
        assert_eq!(state(&project), before, "{step:?}");
        assert_eq!(state(&project), {
            install(&first, &project)?;
            state(&project)
        });

        assert!(install_with(&second, &project, &cut).is_err(), "{step:?}");
        let installed = install(&second, &project)?;
        assert_eq!(fs::read(&installed)?, b"second library", "{step:?}");
        let (descriptor, list) = state(&project);
        let version = installed
            .parent()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .ok_or("no version directory")?;
        assert_eq!(
            descriptor,
            Some(extension_text(version, "frameworks_game_2.dll")),
            "{step:?}"
        );
        assert_eq!(list, before.1, "{step:?}");
        assert!(!project.join("frameworks_generated/state/journal").exists());
    }
    Ok(())
}

#[test]
fn a_first_installation_cut_anywhere_can_be_made_again() -> Outcome {
    for (at, step) in STEPS.iter().enumerate() {
        let root = fresh(&["first-cut-", &at.to_string()].concat())?;
        let project = root.join("project");
        let only = generation(&root.join("store"), 1, b"only library")?;
        let cut = |now: Step| {
            if now == *step {
                Err(io::Error::other("cut"))
            } else {
                Ok(())
            }
        };
        assert!(install_with(&only, &project, &cut).is_err(), "{step:?}");
        let installed = install(&only, &project)?;
        assert_eq!(fs::read(installed)?, b"only library", "{step:?}");
        assert_eq!(state(&project).1, Some([RESOURCE, "\n"].concat()));
    }
    Ok(())
}

#[test]
fn a_list_someone_else_changes_during_an_installation_is_kept() -> Outcome {
    let root = fresh("conflict")?;
    let store = root.join("store");
    let project = root.join("project");
    let first = generation(&store, 1, b"first library")?;
    let second = generation(&store, 2, b"second library")?;
    install(&first, &project)?;
    let descriptor = state(&project).0;

    // The list is rewritten by another writer once the descriptor is in place,
    // and the installation is cut at the next step.
    let theirs = "res://theirs.gdextension\n";
    let seen = Cell::new(false);
    let meddle = |now: Step| {
        if now == Step::Descriptor {
            seen.set(true);
            fs::write(project.join(".godot/extension_list.cfg"), theirs)?;
            return Err(io::Error::other("cut"));
        }
        Ok(())
    };
    assert!(install_with(&second, &project, &meddle).is_err());
    assert!(seen.get());
    assert!(
        install(&second, &project).is_err(),
        "a conflict was ignored"
    );
    assert_eq!(state(&project), (descriptor, Some(theirs.to_string())));
    assert!(project.join("frameworks_generated/state/journal").is_file());
    Ok(())
}
#[test]
fn project_replacement_is_rejected_and_the_session_owns_its_lock() -> Outcome {
    let root = fresh("session")?;
    let original = root.join("game");
    let settings = "[application]\nrun/main_scene=\"res://main.tscn\"\n";
    fs::create_dir(&original)?;
    fs::write(original.join("project.godot"), settings)?;
    let game = super::Project::capture(&original)?;
    let built = generation(&root.join("store"), 1, b"library")?;
    let run = || super::install_for_run(&built, game.dir(), Some(&game));
    let moved = root.join("away");
    fs::rename(&original, &moved)?;
    assert!(run().is_err());
    assert!(!original.exists());
    fs::create_dir(&original)?;
    fs::write(original.join("project.godot"), settings)?;
    assert!(run().is_err());
    assert_eq!(fs::read_dir(&original)?.count(), 1);
    fs::rename(&original, root.join("other"))?;
    fs::rename(moved, &original)?;
    let guard = run()?;
    guard.check()?;
    assert!(run().is_err());
    drop(guard);
    run()?.check()?;
    Ok(())
}

#[test]
fn a_displaced_list_is_recoverable_and_a_concurrent_writer_survives() -> Outcome {
    for step in [Step::ListCompared, Step::ListMoved] {
        let root = fresh("list")?;
        let built = generation(&root.join("store"), 1, b"library")?;
        let game = root.join("game");
        fs::create_dir_all(game.join(".godot"))?;
        let list = game.join(".godot/extension_list.cfg");
        let first = "res://first.gdextension\r\n";
        let other = "res://third.gdextension\r\n";
        fs::write(&list, first)?;
        let hook = |at: Step| {
            if at == step {
                if at == Step::ListCompared {
                    fs::write(&list, other)?;
                } else {
                    return Err(io::Error::other("power cut"));
                }
            }
            Ok(())
        };
        assert!(install_with(&built, &game, &hook).is_err());
        if step == Step::ListCompared {
            assert!(install(&built, &game).is_err());
            assert_eq!(fs::read_to_string(&list)?, other);
        } else {
            install(&built, &game)?;
            install(&built, &game)?;
            assert_eq!(fs::read(&list)?, registered(first.as_bytes())?);
        }
    }
    Ok(())
}

#[test]
fn registration_is_bounded_after_appending_the_resource() -> Outcome {
    for eol in ["\n", "\r\n"] {
        let limit = usize::try_from(super::TEXT)?;
        let room = limit - RESOURCE.len() - 2 * eol.len();
        let mut original = [" ".repeat(room), String::from(eol)].concat();
        assert_eq!(registered(original.as_bytes())?.len(), limit);
        original.insert(0, ' ');
        assert!(registered(original.as_bytes()).is_err());
    }
    Ok(())
}

#[test]
fn the_old_empty_version_can_be_bypassed_without_deleting_it() -> Outcome {
    let root = fresh("legacy-gap")?;
    let game = root.join("game");
    let built = generation(&root.join("store"), 1, b"version")?;
    let version = [manifest::hex(built.manifest().library.sum), "-1".into()].concat();
    let owned = game.join(super::OWNED);
    let empty = owned.join(version);
    fs::create_dir_all(&empty)?;
    fs::create_dir_all(owned.join("state"))?;
    fs::write(owned.join("owner"), super::OWNER)?;
    fs::write(owned.join("state/frameworks_game_1.dll"), b"version")?;
    let path = install(&built, &game)?;
    assert_eq!(path, install(&built, &game)?);
    assert_eq!(fs::read(path)?, b"version");
    assert_eq!(fs::read_dir(empty)?.count(), 0);
    Ok(())
}

#[test]
fn a_legacy_journal_accepts_only_the_exact_old_overshoot() -> Outcome {
    use super::formats::{Journal, Leaf};
    let before = vec![b' '; super::TEXT as usize];
    let after = super::registration(&before)?;
    assert!(after.len() > before.len());
    let blank = || Leaf {
        before: None,
        after: None,
    };
    let mut journal = Journal {
        version: String::from("0000000000000000-1"),
        record: blank(),
        descriptor: blank(),
        list: Leaf {
            before: Some(before),
            after: Some(after),
        },
    };
    assert!(Journal::parse(&journal.text()).is_ok());
    let bytes = journal.list.after.as_mut().ok_or("no post-image")?;
    if let Some(first) = bytes.first_mut() {
        *first = b'x';
    }
    assert!(Journal::parse(&journal.text()).is_err());
    Ok(())
}

#[test]
fn a_new_creator_in_the_gap_wins_without_losing_the_old_list() -> Outcome {
    let root = fresh("creator")?;
    let built = generation(&root.join("store"), 1, b"library")?;
    let game = root.join("game");
    fs::create_dir_all(game.join(".godot"))?;
    let list = game.join(".godot/extension_list.cfg");
    let previous = b"res://previous.gdextension\n";
    let foreign = b"res://concurrent.gdextension\n";
    fs::write(&list, previous)?;
    let hook = |step| {
        if step == Step::ListMoved {
            crate::paths::new_file(&list, foreign)?;
        }
        Ok(())
    };
    assert!(install_with(&built, &game, &hook).is_err());
    assert!(install(&built, &game).is_err());
    assert_eq!(fs::read(list)?, foreign);
    let state = game.join(super::OWNED).join("state");
    assert_eq!(fs::read(state.join("list.displaced"))?, previous);
    assert!(state.join("journal").exists());
    Ok(())
}
