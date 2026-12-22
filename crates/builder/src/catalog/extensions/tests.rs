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

const DESCRIPTOR: &str = "[libraries]\nwindows.x86_64 = \"res://addons/a/a.dll\"\nlinux.x86_64 = \"res://addons/a/a.so\"\n[dependencies]\nwindows.x86_64 = { \"res://addons/a/beside.dll\" : \"\" }\n";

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
        ("addons/a/a.dll", "library"),
        ("addons/a/beside.dll", "dependency"),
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
    for file in ["a.gdextension", "a.dll", "beside.dll"] {
        assert!(scratch.join("addons/a").join(file).is_file(), "{file}");
    }
    // No setting, scene or library for another system is taken.
    for file in ["project.godot", "main.tscn", "addons/a/a.so"] {
        assert!(!scratch.join(file).exists(), "{file}");
    }
    // Another library of the same name is another answer.
    fs::write(root.join("addons/a/a.dll"), "another")?;
    assert_ne!(gather(&root, &idle, &[])?.digest(), inputs.digest());
    Ok(())
}

#[test]
fn a_file_that_is_missing_is_named_and_nothing_is_kept() -> Outcome {
    let root = project("missing")?;
    let store = root.with_file_name("missing-store");
    let engine = root.join("never-run.exe");
    let idle = AtomicBool::new(false);
    for gone in ["beside.dll", "a.dll"] {
        let file = root.join("addons/a").join(gone);
        fs::remove_file(&file)?;
        let why = said(gather(&root, &idle, &[]))?;
        let named = if gone == "a.dll" {
            "a.gdextension"
        } else {
            gone
        };
        assert!(why.contains(named), "{why}");
        fs::write(&file, "back")?;
    }
    assert!(stored_classes(&store, &root).is_none());
    // Code of another language is told before the engine is looked for.
    fs::write(root.join("enemy.gd"), "extends Node\n")?;
    let known = Catalog::new("4.8", Vec::new(), Vec::new()).ok_or("no catalog")?;
    let asked = refresh_classes(&store, Some(&engine), (&root, &[]), &known, &idle);
    let why = said(asked)?;
    assert!(why.contains("enemy.gd"), "{why}");
    assert!(stored_classes(&store, &root).is_none());
    Ok(())
}
