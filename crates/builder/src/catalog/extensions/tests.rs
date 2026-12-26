//! What of a project is laid out for the engine to say its classes, and what is refused before
//! the engine is asked.

use super::gather;
use crate::catalog::{refresh_classes, stored_classes};
use crate::store::StoreError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use visual::catalog::Catalog;

type Outcome = Result<(), Box<dyn std::error::Error>>;

const DESCRIPTOR: &str = "[libraries]\nlinux.x86_64 = \"res://addons/a/a.so\"\nmacos.x86_64 = \"res://addons/a/a.dylib\"\n[dependencies]\nlinux.x86_64 = { \"res://addons/a/beside.so\" : \"\" }\n";

fn project(name: &str) -> std::io::Result<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/extension-inputs")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::create_dir_all(root.join("addons/a"))?;
    let files = [
        ("project.godot", "config_version=5\n"),
        ("main.tscn", "[gd_scene format=3]\n"),
        ("addons/a/a.gdextension", DESCRIPTOR),
        ("addons/a/a.so", "library"),
        ("addons/a/beside.so", "dependency"),
    ];
    for (file, text) in files {
        fs::write(root.join(file), text)?;
    }
    Ok(root)
}

fn said(outcome: Result<impl std::fmt::Debug, StoreError>) -> Result<String, String> {
    match outcome {
        Err(why) => Ok(why.to_string()),
        Ok(held) => Err(["nothing was refused: ", std::any::type_name_of_val(&held)].concat()),
    }
}

#[test]
fn only_the_extensions_go_to_the_engine_at_their_own_places() -> Outcome {
    let root = project("places")?;
    let idle = AtomicBool::new(false);
    let inputs = gather(&root, &idle, &[])?;
    assert_eq!(inputs.descriptors(), ["res://addons/a/a.gdextension"]);
    let scratch = root.with_file_name("places-scratch");
    match fs::remove_dir_all(&scratch) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    fs::create_dir(&scratch)?;
    inputs.place(&scratch)?;
    for file in ["a.gdextension", "a.so", "beside.so"] {
        assert!(scratch.join("addons/a").join(file).is_file(), "{file}");
    }
    // No setting, scene or library for another system is taken.
    for file in ["project.godot", "main.tscn", "addons/a/a.dylib"] {
        assert!(!scratch.join(file).exists(), "{file}");
    }
    // Another library of the same name is another answer.
    fs::write(root.join("addons/a/a.so"), "another")?;
    assert_ne!(gather(&root, &idle, &[])?.digest(), inputs.digest());
    Ok(())
}

#[test]
fn the_built_library_of_the_game_goes_to_the_engine_and_a_new_build_keeps_the_answer() -> Outcome {
    let root = project("built")?;
    let idle = AtomicBool::new(false);
    fs::create_dir_all(root.join("frameworks_generated/1"))?;
    let library = "res://frameworks_generated/1/frameworks_game_1.so";
    fs::write(
        root.join("frameworks_generated/frameworks_game.gdextension"),
        ["[libraries]\nlinux.debug.x86_64 = \"", library, "\"\n"].concat(),
    )?;
    fs::write(
        root.join("frameworks_generated/1/frameworks_game_1.so"),
        "one build",
    )?;
    let inputs = gather(&root, &idle, &[])?;
    let built = "res://frameworks_generated/frameworks_game.gdextension";
    assert!(inputs.descriptors().contains(&built), "the game is loaded");
    let scratch = root.with_file_name("built-scratch");
    match fs::remove_dir_all(&scratch) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    fs::create_dir(&scratch)?;
    inputs.place(&scratch)?;
    assert!(
        scratch
            .join("frameworks_generated/1/frameworks_game_1.so")
            .is_file()
    );
    // Its classes are those of the cores: what was read of the project stays good.
    fs::write(
        root.join("frameworks_generated/1/frameworks_game_1.so"),
        "the next build",
    )?;
    assert_eq!(gather(&root, &idle, &[])?.digest(), inputs.digest());
    let left = gather(&root, &idle, &["frameworks_game.gdextension"])?;
    assert_eq!(left.descriptors(), ["res://addons/a/a.gdextension"]);
    Ok(())
}

#[test]
fn a_file_that_is_missing_is_named_and_nothing_is_kept() -> Outcome {
    let root = project("missing")?;
    let store = root.with_file_name("missing-store");
    let engine = root.join("never-run");
    let idle = AtomicBool::new(false);
    for gone in ["beside.so", "a.so"] {
        let file = root.join("addons/a").join(gone);
        fs::remove_file(&file)?;
        let why = said(gather(&root, &idle, &[]))?;
        let named = if gone == "a.so" {
            "a.gdextension"
        } else {
            gone
        };
        assert!(why.contains(named), "{why}");
        fs::write(&file, "back")?;
    }
    assert!(stored_classes(&store, (&root, &[]), None, &idle).is_none());
    // Code of another language is told before the engine is looked for.
    let scene = "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"Script\" path=\"res://enemy.gd\" id=\"1\"]\n";
    fs::write(root.join("main.tscn"), scene)?;
    let known = Catalog::new("4.8", Vec::new(), Vec::new()).ok_or("no catalog")?;
    let asked = refresh_classes(&store, Some(&engine), (&root, &[]), &known, &idle);
    let why = said(asked)?;
    assert!(why.contains("enemy.gd"), "{why}");
    assert!(stored_classes(&store, (&root, &[]), None, &idle).is_none());
    Ok(())
}

/// The project of [`project`] with `text` as its descriptor.
fn described(name: &str, text: &str) -> std::io::Result<PathBuf> {
    let root = project(name)?;
    fs::write(root.join("addons/a/a.gdextension"), text)?;
    Ok(root)
}

#[test]
fn a_release_library_does_not_stand_in_for_the_one_the_editor_takes() -> Outcome {
    let text = "[libraries]\nlinux.debug.x86_64 = \"res://addons/a/debug.so\"\nlinux.release.x86_64 = \"res://addons/a/a.so\"\n";
    let root = described("debug-missing", text)?;
    let why = said(gather(&root, &AtomicBool::new(false), &[]))?;
    for part in ["a.gdextension:2", "debug.so", "linux"] {
        assert!(why.contains(part), "{why}");
    }
    Ok(())
}

#[test]
fn a_descriptor_without_an_entry_for_this_engine_is_refused() -> Outcome {
    let text = "[libraries]\nmacos.x86_64 = \"res://addons/a/a.dylib\"\n";
    let root = described("no-entry", text)?;
    let why = said(gather(&root, &AtomicBool::new(false), &[]))?;
    assert!(why.contains("a.gdextension"), "{why}");
    Ok(())
}

#[test]
fn only_what_the_selected_entry_needs_is_asked_for_and_once() -> Outcome {
    // A dependency of another system, the place a copy goes to, and one library twice.
    let text = "[libraries]\nlinux.x86_64 = \"res://addons/a/a.so\"\n[dependencies]\nmacos.x86_64 = { \"res://addons/a/other.dylib\" : \"\" }\nlinux.debug = {\n\"res://addons/a/beside.so\" : \"bin/copy.so\",\n\"res://addons/a/Beside.so\" : \"\",\n\"res://addons/a/a.so\" : \"\"\n}\n";
    let root = described("selected", text)?;
    let idle = AtomicBool::new(false);
    // Names that differ only in case are two files, and each has to be there.
    let why = said(gather(&root, &idle, &[]))?;
    assert!(why.contains("Beside.so"), "{why}");
    fs::write(root.join("addons/a/Beside.so"), "another dependency")?;
    let inputs = gather(&root, &idle, &[])?;
    let scratch = root.with_file_name("selected-scratch");
    match fs::remove_dir_all(&scratch) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    fs::create_dir(&scratch)?;
    inputs.place(&scratch)?;
    assert!(scratch.join("addons/a/beside.so").is_file());
    Ok(())
}

#[test]
fn a_library_that_changes_while_it_is_copied_is_not_admitted() -> Outcome {
    let root = project("changed")?;
    let inputs = gather(&root, &AtomicBool::new(false), &[])?;
    fs::write(root.join("addons/a/a.so"), "exchanged")?;
    let scratch = root.with_file_name("changed-scratch");
    match fs::remove_dir_all(&scratch) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    fs::create_dir(&scratch)?;
    let why = said(inputs.place(&scratch))?;
    assert!(why.contains("changed"), "{why}");
    Ok(())
}

#[test]
fn cancelling_stops_the_reading_of_the_libraries() -> Outcome {
    let root = project("cancelled")?;
    assert!(gather(&root, &AtomicBool::new(true), &[]).is_err());
    Ok(())
}
