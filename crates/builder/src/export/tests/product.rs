//! What a game may not carry, and what it may not lack.

use super::{ExportError, Outcome, check, folder};
use crate::export::{complete, product_only};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

fn refusal(result: Result<(), ExportError>) -> String {
    match result {
        Err(ExportError::Refused(why)) => why,
        _ => String::new(),
    }
}

#[test]
fn the_development_library_is_never_part_of_a_game() -> Outcome {
    let out = folder("development-library")?;
    let name = "Frameworks_Development.dll";
    fs::write(out.join(name), "adapter")?;
    let why = refusal(check(&out, &[PathBuf::from(name)], None, &[]));
    assert!(why.contains(name), "{why}");
    Ok(())
}

#[test]
fn a_project_that_holds_what_only_development_runs_is_not_exported() -> Outcome {
    let cancel = AtomicBool::new(false);
    for (case, file, named) in [
        (
            "descriptor",
            "deep/frameworks_development.gdextension",
            "res://deep/frameworks_development.gdextension",
        ),
        (
            "bridge",
            "addons/frameworks_bridge/notes.txt",
            "res://addons/frameworks_bridge",
        ),
    ] {
        let project = folder(&["product-", case].concat())?;
        product_only(&project, &cancel)?;
        let path = project.join(file);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, "held")?;
        let why = refusal(product_only(&project, &cancel));
        assert!(why.contains(named), "{case}: {why}");
        assert!(path.is_file(), "the file of the author stays");
    }
    Ok(())
}

/// A game without documents is as broken by a missing library as any other.
#[test]
fn a_declared_library_that_the_engine_lacks_refuses_the_game() {
    // As Godot 4.8 says it in English and in Spanish.
    for said in [
        "WARNING: GDExtension: No \"x86_64\" library found for GDExtension: \
         \"res://mine.gdextension\". Possible feature flags for your platform: pc, windows, \
         x86_64",
        "WARNING: GDExtensi\u{f3}n: No se encontr\u{f3} la librer\u{ed}a \"x86_64\" para \
         GDExtension: \"res://mine.gdextension\". Indicadores posibles de caracter\u{ed}sticas \
         para tu plataforma: pc, windows, x86_64",
    ] {
        assert!(
            refusal(complete(said)).contains("res://mine.gdextension"),
            "{said}"
        );
    }
    // A file of the game that only shares a word with that line is not one.
    assert!(complete("savepack: end\nsavepack: Storing res://mine.gdextension\nwindows").is_ok());
}
