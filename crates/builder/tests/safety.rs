//! What the store refuses to write, trust or install.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use builder::{Profile, Store, StoreError, install};
use compiler::{Generated, SourceFile};
use engine::{generated, repository};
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

/// A good generation of the corpus, copied into a store of its own that the
/// test may damage. The build itself reuses the cache of the shared store.
fn copied(name: &str) -> Made<(Store, builder::Generation)> {
    let shared = Store::open(&repository().join("target/game-store-debug"))?;
    let built = shared.build(&generated()?, Profile::Debug, &AtomicBool::new(false))?;
    let source = built.generation.library.parent().ok_or("no directory")?;
    let root = fresh(name)?;
    let store = Store::open(&root)?;
    let number = built.generation.number.to_string();
    copy_directory(source, &root.join("generations").join(&number))?;
    let generation = store.active()?.ok_or("the copy is not a generation")?;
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
    let crate_dir = store.crate_dir(&program, Profile::Debug);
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
    install(&generation, &project)?;
    assert!(
        project
            .join("bin")
            .join(generation.library.file_name().ok_or("name")?)
            .is_file()
    );

    let mut bytes = fs::read(&generation.library)?;
    let middle = bytes.len() / 2;
    let held = bytes.get_mut(middle).ok_or("empty library")?;
    *held ^= 0xff;
    fs::write(&generation.library, &bytes)?;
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
    assert!(!other.join("frameworks_game.gdextension").exists());

    fs::write(&generation.library, &bytes[..middle])?;
    assert_eq!(
        store.active()?,
        None,
        "a truncated library is still a generation"
    );
    Ok(())
}

#[test]
fn an_installation_that_cannot_complete_leaves_the_project_as_it_was() -> Outcome {
    let (store, generation) = copied("game-install")?;
    let project = fresh("game-install-project")?;
    install(&generation, &project)?;
    let manifest = fs::read_to_string(project.join("frameworks_game.gdextension"))?;
    let library = project
        .join("bin")
        .join(generation.library.file_name().ok_or("name")?);

    // A second generation whose library is gone: it fails before touching
    // the project.
    let broken = store.active()?.ok_or("nothing active")?;
    let mut missing = broken.clone();
    missing.library = broken.library.with_file_name("frameworks_game_0.dll");
    assert!(install(&missing, &project).is_err());
    assert_eq!(
        fs::read_to_string(project.join("frameworks_game.gdextension"))?,
        manifest
    );
    assert!(
        library.is_file(),
        "the installed library was removed by a failed install"
    );
    assert_eq!(
        fs::read_dir(project.join("bin"))?.count(),
        1,
        "a temporary file was left"
    );
    Ok(())
}
