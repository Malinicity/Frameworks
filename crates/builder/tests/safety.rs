//! What the store refuses to write, trust or install.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "engine/clear.rs"]
mod reuse;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use builder::{Profile, Store, StoreError, install};
use compiler::{Generated, SourceFile};
use engine::{generated, repository};
use reuse::clear;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use support::{Made, Outcome};

fn fresh(name: &str) -> Made<std::path::PathBuf> {
    let root = repository().join("target").join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(root)
}

fn copy_directory(from: &Path, to: &Path) -> Outcome {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        fs::copy(entry.path(), to.join(entry.file_name()))?;
    }
    Ok(())
}

/// A good generation of the corpus, copied with its activation into a store of
/// its own that the test may damage. The build reuses the shared cache.
fn copied(name: &str) -> Made<(Store, builder::Generation)> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let shared_root = repository().join("target/game-store-debug");
    let shared = Store::open(&shared_root)?;
    let built = shared.build(&generated()?, Profile::Debug, &AtomicBool::new(false))?;
    shared.activate(&built.generation)?;
    let source = built.generation.library().parent().ok_or("no directory")?;
    // A store of an earlier run is emptied, not removed: the tests that build a
    // second generation in it would compile every dependency again.
    let root = repository().join("target").join(name);
    clear(&root)?;
    Store::open(&root)?;
    let number = built.generation.number().to_string();
    copy_directory(source, &root.join("generations").join(&number))?;
    for receipt in ["active.0", "active.1"] {
        if shared_root.join(receipt).is_file() {
            fs::copy(shared_root.join(receipt), root.join(receipt))?;
        }
    }
    let store = Store::open(&root)?;
    let generation = store.active()?.ok_or("the copy is not a generation")?;
    assert_eq!(generation.number(), built.generation.number());
    generation.verify()?;
    Ok((store, generation))
}

#[test]
fn a_generated_file_that_leaves_its_crate_is_refused_before_anything_is_written() -> Outcome {
    let root = fresh("game-contain")?;
    let store = Store::open(&root)?;
    let good = generated()?;
    for path in [
        "../escape.txt",
        "src/../../escape.txt",
        "/escape.txt",
        "C:/escape.txt",
        "",
    ] {
        let mut program = good.clone();
        program.files.push(SourceFile {
            path: path.into(),
            text: "x".into(),
        });
        let outcome = store.build(&program, Profile::Debug, &AtomicBool::new(false));
        assert!(
            matches!(outcome, Err(StoreError::Refused(_))),
            "{path:?} was not refused: {outcome:?}"
        );
    }
    assert!(!root.join("crates/escape.txt").exists());
    assert!(!root.join("escape.txt").exists());
    Ok(())
}

#[test]
fn a_crate_directory_replaced_by_a_junction_is_not_followed() -> Outcome {
    let root = fresh("game-junction")?;
    let outside = fresh("game-junction-outside")?;
    fs::create_dir_all(&outside)?;
    let outside = fs::canonicalize(&outside)?;
    let outside = outside.to_string_lossy().replace(r"\\?\", "");
    let store = Store::open(&root)?;
    let program: Generated = generated()?;
    let crate_dir = store.crate_dir(Profile::Debug);
    fs::create_dir_all(&crate_dir)?;
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(crate_dir.join("src"))
        .arg(&outside)
        .output()?;
    assert!(
        made.status.success(),
        "the junction could not be made: {}",
        String::from_utf8_lossy(&made.stderr)
    );
    let outcome = store.build(&program, Profile::Debug, &AtomicBool::new(false));
    assert!(
        matches!(outcome, Err(StoreError::Refused(_))),
        "{outcome:?}"
    );
    assert_eq!(
        fs::read_dir(&outside)?.count(),
        0,
        "a file went through the junction"
    );
    Ok(())
}

#[test]
fn a_modified_or_truncated_library_is_not_trusted_activated_or_installed() -> Outcome {
    let (store, generation) = copied("game-integrity")?;
    let project = fresh("game-integrity-project")?;
    let installed = install(&generation, &project)?;
    assert!(installed.starts_with(project.join("frameworks_generated")));
    assert!(installed.is_file());

    let mut bytes = fs::read(generation.library())?;
    let middle = bytes.len() / 2;
    let held = bytes.get_mut(middle).ok_or("empty library")?;
    *held ^= 0xff;
    fs::write(generation.library(), &bytes)?;
    assert!(generation.verify().is_err(), "an edited library passed");
    assert!(
        store.activate(&generation).is_err(),
        "an edited library was activated"
    );
    let other = fresh("game-integrity-other")?;
    assert!(
        install(&generation, &other).is_err(),
        "an edited library was installed"
    );
    assert!(!other.join("frameworks_generated").exists());

    fs::write(generation.library(), &bytes[..middle])?;
    assert_eq!(
        store.active()?,
        None,
        "a truncated library is still a generation"
    );
    Ok(())
}

/// Everything in `project` that is not the installer's, with its bytes.
fn foreign(project: &Path) -> Made<BTreeMap<std::path::PathBuf, Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut open = vec![project.to_path_buf()];
    while let Some(directory) = open.pop() {
        for entry in fs::read_dir(directory)? {
            let path = entry?.path();
            let name = path.strip_prefix(project)?.to_path_buf();
            let ours = name.starts_with("frameworks_generated")
                || name == Path::new(".godot/extension_list.cfg");
            if ours {
                continue;
            }
            if path.is_dir() {
                found.insert(name, Vec::new());
                open.push(path);
            } else {
                found.insert(name, fs::read(&path)?);
            }
        }
    }
    Ok(found)
}

#[test]
fn an_installation_keeps_every_file_of_the_project() -> Outcome {
    let (store, generation) = copied("game-keep")?;
    let project = fresh("game-keep-project")?;
    let bin = project.join("bin");
    fs::create_dir_all(bin.join("keep"))?;
    for name in ["other.dll", "other.pdb", "frameworks_game_999.dll", "plain"] {
        fs::write(bin.join(name), name.as_bytes())?;
    }
    fs::write(project.join("project.godot"), "config_version=5\n")?;
    fs::create_dir_all(project.join(".godot"))?;
    let list = project.join(".godot/extension_list.cfg");
    fs::write(&list, "res://other.gdextension")?;
    let before = foreign(&project)?;

    let installed = install(&generation, &project)?;
    assert_eq!(foreign(&project)?, before);
    assert!(installed.starts_with(project.join("frameworks_generated")));
    let registered = ["res://other.gdextension\n", builder::RESOURCE, "\n"].concat();
    assert_eq!(fs::read_to_string(&list)?, registered);
    assert_eq!(install(&generation, &project)?, installed);
    assert_eq!(foreign(&project)?, before);
    assert_eq!(fs::read_to_string(&list)?, registered);

    // A second generation goes beside the first, which may still be open.
    let second = store.build(&broken_free()?, Profile::Debug, &AtomicBool::new(false))?;
    let next = install(&second.generation, &project)?;
    assert_ne!(next, installed);
    assert!(installed.is_file());
    assert_eq!(foreign(&project)?, before);
    assert_eq!(fs::read_to_string(&list)?, registered);
    Ok(())
}

/// The corpus with one more line of source, so that it is another library.
fn broken_free() -> Made<Generated> {
    let mut program = generated()?;
    let file = program
        .files
        .iter_mut()
        .find(|item| item.path.ends_with("functions.rs"))
        .ok_or("no functions file")?;
    file.text.push_str("\n// a second generation\n");
    Ok(program)
}

fn junction(at: &Path, to: &Path) -> Outcome {
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(std::path::absolute(at)?)
        .arg(to)
        .output()?;
    if !made.status.success() {
        return Err(String::from_utf8_lossy(&made.stderr).into_owned().into());
    }
    Ok(())
}

#[test]
fn an_installation_refuses_what_it_does_not_own_and_changes_nothing() -> Outcome {
    let (_store, generation) = copied("game-refuse")?;
    let outside = fresh("game-refuse-outside")?;
    fs::create_dir_all(&outside)?;
    let outside = fs::canonicalize(&outside)?;
    let outside = std::path::PathBuf::from(outside.to_string_lossy().replace(r"\\?\", ""));

    type Setup = fn(&Path, &Path) -> Outcome;
    let cases: [(&str, Setup); 6] = [
        ("legacy-file", |project, _| {
            fs::write(project.join("frameworks_game.gdextension"), "old")?;
            Ok(())
        }),
        ("legacy-line", |project, _| {
            fs::create_dir_all(project.join(".godot"))?;
            fs::write(
                project.join(".godot/extension_list.cfg"),
                "res://frameworks_game.gdextension\n",
            )?;
            Ok(())
        }),
        ("unmarked", |project, _| {
            fs::create_dir_all(project.join("frameworks_generated"))?;
            fs::write(project.join("frameworks_generated/mine.txt"), "mine")?;
            Ok(())
        }),
        ("registered-without-owner", |project, _| {
            fs::create_dir_all(project.join(".godot"))?;
            fs::write(
                project.join(".godot/extension_list.cfg"),
                [builder::RESOURCE, "\n"].concat(),
            )?;
            Ok(())
        }),
        ("root-junction", |project, outside| {
            junction(&project.join("frameworks_generated"), outside)
        }),
        ("engine-junction", |project, outside| {
            junction(&project.join(".godot"), outside)
        }),
    ];
    for (name, setup) in cases {
        let project = fresh(&["game-refuse-", name].concat())?;
        fs::create_dir_all(&project)?;
        setup(&project, &outside)?;
        let before = foreign(&project)?;
        let list = fs::read(project.join(".godot/extension_list.cfg")).ok();
        let outcome = install(&generation, &project);
        assert!(outcome.is_err(), "{name} was accepted");
        assert_eq!(foreign(&project)?, before, "{name} changed a file");
        assert_eq!(
            fs::read(project.join(".godot/extension_list.cfg")).ok(),
            list,
            "{name} changed the list"
        );
        assert_eq!(fs::read_dir(&outside)?.count(), 0, "{name} wrote outside");
    }
    Ok(())
}

#[test]
fn an_installation_never_writes_through_a_link_and_refuses_a_changed_file() -> Outcome {
    let (store, generation) = copied("game-change")?;
    let project = fresh("game-change-project")?;
    let sentinel = fresh("game-change-sentinel")?;
    fs::create_dir_all(&sentinel)?;
    let sentinel = sentinel.join("list");
    fs::write(&sentinel, "res://other.gdextension\n")?;
    fs::create_dir_all(project.join(".godot"))?;
    let list = project.join(".godot/extension_list.cfg");
    fs::hard_link(&sentinel, &list)?;
    install(&generation, &project)?;
    assert_eq!(fs::read_to_string(&sentinel)?, "res://other.gdextension\n");

    // A list that cannot be replaced leaves the previous installation.
    let descriptor = project.join("frameworks_generated/frameworks_game.gdextension");
    let before = fs::read(&descriptor)?;
    fs::write(&list, "res://other.gdextension\n")?;
    let second = store.build(&broken_free()?, Profile::Debug, &AtomicBool::new(false))?;
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&list)?
    };
    assert!(install(&second.generation, &project).is_err());
    drop(held);
    assert_eq!(fs::read(&descriptor)?, before);
    assert_eq!(fs::read_to_string(&list)?, "res://other.gdextension\n");

    // A descriptor the user edited is theirs now.
    fs::write(&descriptor, "edited")?;
    assert!(install(&second.generation, &project).is_err());
    assert_eq!(fs::read_to_string(&descriptor)?, "edited");
    Ok(())
}
