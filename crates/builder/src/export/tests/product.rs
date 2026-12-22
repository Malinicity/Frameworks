//! What a game may not carry, and what it may not lack.

use super::{ExportError, Outcome, check, folder};
use crate::export::{LACKING, complete, product_only};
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
    let said = ["ERROR: No GDExtension ", LACKING, " mine."].concat();
    assert!(refusal(complete(&said)).contains(LACKING));
    assert!(complete("savepack: end").is_ok());
}
