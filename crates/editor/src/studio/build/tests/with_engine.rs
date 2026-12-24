//! Tests that need the engine. `cargo xtask visual` declares that it does not
//! run Godot and leaves this module out; `test` and `verify` run it.

mod moved;

use super::{Outcome, housed, settle, studio};
use crate::studio::Message;
use crate::studio::build::{Finished, Msg, Next, worker};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::reference::tests::{class, entry, method};
use crate::studio::reference::{self, Reading, Shared};
use builder::StoreError;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::catalog::{Catalog, Form};
use visual::graph::{Edit, Endpoint, Kind, Pin};
use visual::semantic::{PartId, Receiver, TextureFile, WidgetClass, WidgetEdit, WidgetProperty};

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
    let held = library.installed.library();
    assert!(held.is_file() && held.starts_with(state.join("sandbox")));
    library
        .installed
        .check()
        .map_err(|_| "unexpected installed bytes")?;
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

    // A document of elsewhere runs alone beside a project with documents of
    // its own, and nothing reaches the project.
    let other = own.join("other.fwdoc");
    let settings = "[application]\nrun/main_scene=\"res://main.tscn\"\n";
    std::fs::create_dir_all(&own).map_err(|_| "no project")?;
    std::fs::write(own.join("project.godot"), settings).map_err(|_| "no project")?;
    std::fs::write(&other, "").map_err(|_| "no document")?;
    studio.choose_project(Some(own.clone()));
    studio.allow_project()?;
    studio.run.start_waiting();
    let work = studio.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    let Next::Commit(committal) = settle(&mut studio, work) else {
        return Err("a loose document was not built");
    };
    let activated = committal.run();
    let Next::Install(installation) = studio.committed(token, activated) else {
        return Err("a loose document was not installed to run");
    };
    let Next::Launch(library) = studio.installed(token, installation.run()) else {
        return Err("a loose document does not run");
    };
    assert!(
        library
            .installed
            .library()
            .starts_with(state.join("sandbox"))
    );
    drop(library);
    assert!(!own.join("frameworks_generated").exists());
    std::fs::remove_file(other).map_err(|_| "not removed")?;

    // A project that cannot take it: built, not installed, not launched.
    let foreign = own.join("frameworks_generated");
    std::fs::create_dir_all(&foreign).map_err(|_| "no project")?;
    std::fs::write(foreign.join("notes.txt"), "mine").map_err(|_| "no project")?;
    housed(&mut studio, &own)?;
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

/// A preview loads nothing of the project: it is built into a folder of its
/// own, which goes with the library.
#[test]
fn a_preview_runs_in_a_project_of_its_own_and_leaves_nothing() -> Outcome {
    let state = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-preview");
    let state = std::path::absolute(state).map_err(|_| "no state folder")?;
    let own = state.join("own-project");
    remove(&own)?;
    std::fs::create_dir_all(&own).map_err(|_| "no project")?;
    // No main scene, and an autoload that is not there: the engine says so only when it starts
    // the project, which is what shows that it did.
    let settings = "config_version=5\n\n[autoload]\nWitness=\"*res://witness.tscn\"\n";
    std::fs::write(own.join("project.godot"), settings).map_err(|_| "no project")?;
    let mut studio = studio()?;
    studio.build.store = Some(state.join("build"));
    studio.choose_project(Some(own.clone()));
    studio.allow_project()?;
    // What the class shows of the project goes with the preview.
    let gradient = "[gd_resource type=\"GradientTexture1D\" format=3]\n\n[resource]\n";
    std::fs::write(own.join("face.tres"), gradient).map_err(|_| "no texture")?;
    textured(&mut studio, &["res://face.tres", "res://gone.png"])?;

    studio.run.preview_waiting("Nothing");
    let work = studio.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    let Next::Commit(committal) = settle(&mut studio, work) else {
        return Err("not committing the preview");
    };
    let activated = committal.run();
    let Next::Install(installation) = studio.committed(token, activated) else {
        return Err("not installing the preview");
    };
    let Next::Launch(library) = studio.installed(token, installation.run()) else {
        return Err("not launching the preview");
    };
    let beside = |held: &Path| held.parent() == Some(&state);
    let folder = library.installed.library().ancestors();
    let folder = folder
        .into_iter()
        .find(|held| beside(held))
        .map(Path::to_path_buf)
        .ok_or("the preview is not in the state folder")?;
    assert_ne!(folder, own);
    assert!(folder.join("preview.tscn").is_file());
    assert!(folder.join("face.tres").is_file(), "no texture");
    let lines = studio.build.lines.iter();
    let said: Vec<_> = lines
        .filter(|line| line.text.starts_with("Not in the preview"))
        .map(|line| line.text.as_str())
        .collect();
    let missing = "Not in the preview: res://gone.png · the project has no such file";
    assert_eq!(said, [missing]);
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let shown = std::process::Command::new(&engine)
        .args(["--headless", "--path"])
        .arg(&folder)
        .args(["--", "Nothing"])
        .output()
        .map_err(|_| "the engine did not start")?;
    let errors = String::from_utf8_lossy(&shown.stderr);
    assert!(errors.contains("has no instances to preview"), "{errors}");
    assert!(
        !errors.contains("witness.tscn"),
        "the project was started: {errors}"
    );
    assert!(!own.join("frameworks_generated").exists());
    // The same engine does start the project, when the project is what it starts.
    // It is given a main scene first: without one the engine stops to say so.
    let scene = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"Node\"]\n";
    let settings = [
        settings,
        "\n[application]\nrun/main_scene=\"res://main.tscn\"\n",
    ]
    .concat();
    std::fs::write(own.join("main.tscn"), scene).map_err(|_| "no scene")?;
    std::fs::write(own.join("project.godot"), settings).map_err(|_| "no project")?;
    let started = std::process::Command::new(&engine)
        .args(["--headless", "--quit", "--path"])
        .arg(&own)
        .output()
        .map_err(|_| "the engine did not start")?;
    let errors = String::from_utf8_lossy(&started.stderr);
    assert!(
        errors.contains("witness.tscn"),
        "the witness does not work: {errors}"
    );
    drop(library);
    assert!(!folder.exists(), "{}", folder.display());
    Ok(())
}

/// Nothing was ever kept of the engine, so a build asks it: a game that calls
/// the editor is refused all the same.
#[test]
fn a_call_to_the_editor_is_refused_before_any_sync() -> Outcome {
    let state = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-unsynced");
    let state = std::path::absolute(state).map_err(|_| "no state folder")?;
    remove(&state)?;
    let mut studio = studio()?;
    studio.build.store = Some(state.join("build"));

    // The document was made where the engine had been asked about.
    let mut form = method(Vec::new(), None, false);
    if let Form::Method { receiver, .. } = &mut form {
        *receiver = Receiver::Static;
    }
    let members = Vec::from([entry("save_scene", form)]);
    let owners = Vec::from([class("EditorInterface", &[], members)]);
    let made = Catalog::new("engine", owners, Vec::new()).ok_or("not well formed")?;
    studio
        .reference
        .know(Shared::new(made, true, Reading::Alone));
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Function))));
    drop(studio.update(Message::Search(String::from("save_scene"))));
    drop(studio.update(Message::Reference(reference::Msg::Pick(0))));
    let call = studio.selected().ok_or("not placed")?;
    let mut nodes = studio.session().graph().nodes();
    let entry = nodes.find(|node| matches!(node.kind(), Kind::Entry(_)));
    let entry = entry.ok_or("no entry")?.id();
    drop(nodes);
    let from = Endpoint {
        node: entry,
        pin: Pin::Next,
    };
    let to = Endpoint {
        node: call,
        pin: Pin::Enter,
    };
    let (tab, revision) = (studio.workspace.active, studio.session().revision());
    let edit = Message::Commit(tab, revision, Edit::Connect(from, to));
    drop(studio.update(edit));
    studio.reference = reference::State::default();

    let work = studio.admit(true).ok_or("no request was taken")?;
    assert!(matches!(settle(&mut studio, work), Next::Nothing));
    let lines = studio.build.lines.iter();
    let said: Vec<_> = lines.map(|line| line.text.as_str()).collect();
    assert!(
        said.iter()
            .any(|line| line.contains("only the Godot editor has")),
        "{said:?}"
    );
    Ok(())
}

/// A widget in the document in front, with a `TextureRect` for each of `paths`.
fn textured(studio: &mut crate::studio::Studio, paths: &[&str]) -> Outcome {
    let id = studio.refactor(&Refactor::CreateWidget, "");
    let id = id.ok_or("no widget")?;
    for path in paths {
        let add = WidgetEdit::Add {
            parent: PartId(1),
            at: None,
            class: WidgetClass::TextureRect,
        };
        studio.refactor(&Refactor::EditWidget { id, edit: add }, "");
        let symbols = studio.authoring().ok_or("no document")?.symbols();
        let widget = symbols.content(id).and_then(|held| held.widget());
        let node = widget.and_then(|held| held.nodes.last()).ok_or("none")?;
        let texture = TextureFile {
            uid: "".into(),
            path: (*path).into(),
        };
        let set = WidgetEdit::Set {
            node: node.id,
            property: WidgetProperty::Texture(Some(texture)),
        };
        studio.refactor(&Refactor::EditWidget { id, edit: set }, "");
    }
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
