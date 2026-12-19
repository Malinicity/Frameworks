//! Tests that need the engine. `cargo xtask visual` declares that it does not
//! run Godot and leaves this module out; `test` and `verify` run it.

mod moved;

use super::{Outcome, settle, studio};
use crate::studio::Message;
use crate::studio::build::{Finished, Msg, Next, worker};
use crate::studio::declare::{Act, NewSymbol};
use builder::StoreError;
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// The whole admission with a real library: built and loaded by the engine,
/// activated, installed, and only then launched.
#[test]
fn a_run_is_activated_installed_and_only_then_launched() -> Outcome {
    let state = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-admission");
    let state = std::path::absolute(state).map_err(|_| "no state folder")?;
    let store = state.join("build");
    let own = state.join("own-project");
    remove(&state.join("sandbox"))?;
    remove(&own)?;
    let mut studio = studio()?;
    studio.build.store = Some(store.clone());

    studio.run.start_waiting();
    let work = studio.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    let Next::Commit(committal) = settle(&mut studio, work) else {
        return Err("not committing");
    };
    assert_eq!(studio.build_label(), "Activating…");
    // Nothing the library was made from can change while it is activated.
    let revision = studio.workspace.source(None).ok_or("no source")?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Member))));
    drop(studio.update(Message::Build(Msg::Profile)));
    assert!(
        studio.status.contains("being activated"),
        "{}",
        studio.status
    );
    assert_eq!(studio.workspace.source(None), Some(revision));
    assert_eq!(studio.build.profile_label(), "Debug  ▾");

    let activated = committal.run();
    let Next::Install(installation) = studio.committed(token, activated) else {
        return Err("not installing");
    };
    assert_eq!(studio.build_label(), "Installing…");
    let Next::Launch(library) = studio.installed(token, installation.run()) else {
        return Err("not launching");
    };
    assert!(library.library().is_file() && library.library().starts_with(state.join("sandbox")));
    library.check().map_err(|_| "unexpected installed bytes")?;
    drop(library);
    assert_eq!(studio.build_label(), "Built");
    let active = active(&store)?;

    // Canceled after the build and before the commit: nothing is activated.
    let work = studio.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    let Next::Commit(committal) = settle(&mut studio, work) else {
        return Err("not committing again");
    };
    drop(studio.update(Message::Build(Msg::Cancel)));
    let refused = committal.run();
    assert!(refused.is_err(), "a canceled build was activated");
    assert!(matches!(studio.committed(token, refused), Next::Nothing));
    assert_eq!(studio.build_label(), "Build canceled");
    assert_eq!(self::active(&store)?, active);

    // A project that cannot take it: built, not installed, not launched.
    let foreign = own.join("frameworks_generated");
    std::fs::create_dir_all(&foreign).map_err(|_| "no project")?;
    std::fs::write(foreign.join("notes.txt"), "mine").map_err(|_| "no project")?;
    let settings = "[application]\nrun/main_scene=\"res://main.tscn\"\n";
    std::fs::write(own.join("project.godot"), settings).map_err(|_| "no project")?;
    studio.prefs.project = Some(own.clone());
    studio.allow_project();
    studio.run.start_waiting();
    let work = studio.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    let Next::Commit(committal) = settle(&mut studio, work) else {
        return Err("not committing to the project");
    };
    let activated = committal.run();
    let Next::Install(installation) = studio.committed(token, activated) else {
        return Err("not installing into the project");
    };
    let installed = installation.run();
    assert!(matches!(studio.installed(token, installed), Next::Nothing));
    assert_eq!(studio.build_label(), "Built · installation failed");
    let kept = std::fs::read_to_string(foreign.join("notes.txt"));
    assert_eq!(kept.ok().as_deref(), Some("mine"));
    Ok(())
}

fn remove(dir: &Path) -> Result<(), &'static str> {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("a folder of an earlier run could not be removed"),
    }
}

fn active(store: &Path) -> Result<Option<u64>, &'static str> {
    let active = builder::Store::open(store)
        .and_then(|store| store.active())
        .map_err(|_| "the store could not be read")?;
    Ok(active.map(|generation| generation.number()))
}

/// A build that failed with nothing to point at, on a machine that has all it
/// needs: the machine is asked once and the failure is told as it is.
#[test]
fn an_unlocated_failure_on_a_ready_machine_is_told_as_unknown() -> Outcome {
    let generated = crate::studio::authoring::proof().map_err(|_| "no proof program")?;
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let state = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-recheck");
    let root = std::path::absolute(state).map_err(|_| "no state folder")?;
    let error = StoreError::Failed {
        report: builder::Report::default(),
        stderr: String::from("boom"),
    };
    let asked = (Path::new(&engine), root.as_path());
    let mut finished = Finished::default();
    let cancel = AtomicBool::new(false);
    worker::unlocated(&generated, &error, asked, &cancel, &mut finished);
    let lacked: Vec<_> = finished.lacks.iter().map(|held| &held.detail).collect();
    assert!(lacked.is_empty(), "{lacked:?}");
    let told = finished.lines.first().map(|line| line.text.as_str());
    let expected = "The native build failed. Your last working library is unchanged.";
    assert_eq!(told, Some(expected));
    Ok(())
}
