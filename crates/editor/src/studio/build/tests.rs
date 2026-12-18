use super::{Finished, Msg, Next, Progress, Target, Work};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{DockTab, Message, Studio};
use std::path::Path;
use visual::graph::{Edit, GraphError, Kind, Position};

type Outcome = Result<(), &'static str>;

fn sample() -> Result<Studio, &'static str> {
    Studio::new().map_err(GraphError::message)
}

fn studio() -> Result<Studio, &'static str> {
    let mut studio = sample()?;
    // A document of its own that the compiler accepts.
    studio.workspace.create().map_err(GraphError::message)?;
    Ok(studio)
}

/// Do the work of a request and hand its answer to the reducer, as the
/// interface does when the worker ends.
fn settle(studio: &mut Studio, work: Work) -> Next {
    let token = work.token();
    let finished = work.run();
    studio.conclude(token, finished)
}

fn compiled(studio: &mut Studio) -> Result<(), &'static str> {
    let work = studio.admit(false).ok_or("no request was taken")?;
    drop(settle(studio, work));
    Ok(())
}

/// A program that is only ever asked about, never run.
fn pretend_engine(studio: &mut Studio, name: &str) -> Outcome {
    let file = std::env::temp_dir().join(["frameworks-build-", name, ".cmd"].concat());
    std::fs::write(&file, "@exit /b 1\r\n").map_err(|_| "no pretend engine")?;
    studio.prefs.engine = Some(file);
    Ok(())
}

fn add(studio: &mut Studio) {
    drop(studio.update(Message::Add(Kind::Branch)));
}

#[test]
fn a_document_the_compiler_refuses_says_where_and_leads_to_the_node() -> Outcome {
    let mut studio = sample()?;
    assert_eq!(studio.build_label(), "Not compiled");
    // The sample document keeps its nodes outside any function; the compiler
    // refuses them by name instead of compiling them to nothing.
    compiled(&mut studio)?;
    assert_eq!(studio.build.progress, Progress::Refused);
    assert_eq!(studio.build_label(), "Refused");
    assert_eq!(studio.dock, DockTab::Output);
    assert_eq!(studio.build.lines.len(), 1);
    for line in &studio.build.lines {
        assert!(line.text.contains("FC0014"), "{}", line.text);
        assert!(matches!(line.target, Some(Target::Node { .. })));
    }
    assert!(studio.build.generated.is_none());
    Ok(())
}

#[test]
fn the_profile_is_chosen_and_a_build_that_is_not_running_cannot_be_canceled() -> Outcome {
    let mut studio = sample()?;
    assert_eq!(studio.build.profile_label(), "Debug  ▾");
    drop(studio.update(Message::Build(Msg::Profile)));
    assert_eq!(studio.build.profile_label(), "Release  ▾");
    drop(studio.update(Message::Build(Msg::Cancel)));
    assert!(!studio.build.building());
    Ok(())
}

#[test]
fn showing_a_document_differently_keeps_it_compiled_and_changing_it_does_not() -> Outcome {
    let mut studio = studio()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Function))));
    let entry = studio.session().graph().nodes().next();
    let node = entry.map(|node| node.id()).ok_or("there is no node")?;
    compiled(&mut studio)?;
    let lines = &studio.build.lines;
    assert_eq!(studio.build.progress, Progress::Compiled, "{lines:?}");
    assert_eq!(studio.build_label(), "Compiled");

    let revision = studio.session().revision();
    let moved = Edit::Move(node, Position::new(320, 48));
    drop(studio.update(Message::Commit(studio.workspace.active, revision, moved)));
    drop(studio.update(Message::Select(Some(node))));
    drop(studio.update(Message::SetBreakpoint(true)));
    assert_ne!(studio.session().revision(), revision, "nothing was edited");
    assert_eq!(studio.build_label(), "Compiled");

    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Member))));
    assert_eq!(studio.build_label(), "Stale");
    // Undoing it restores the bytes, not the request.
    drop(studio.update(Message::Undo));
    assert_eq!(studio.build_label(), "Stale");
    Ok(())
}

#[test]
fn an_answer_for_a_document_that_changed_is_not_kept_even_when_it_is_changed_back() -> Outcome {
    let mut studio = studio()?;
    let work = studio.admit(false).ok_or("no request was taken")?;
    // The interface goes on working while the request is.
    add(&mut studio);
    drop(studio.update(Message::Undo));
    drop(settle(&mut studio, work));
    assert_eq!(studio.build.progress, Progress::Superseded);
    assert!(studio.build.generated.is_none(), "the old source was kept");
    assert_eq!(studio.build_label(), "Superseded");
    Ok(())
}

#[test]
fn a_document_closed_and_opened_again_is_not_the_one_that_was_asked_about() -> Outcome {
    let mut studio = studio()?;
    let work = studio.admit(false).ok_or("no request was taken")?;
    let first = studio.workspace.active.document();
    studio
        .workspace
        .remove(first)
        .map_err(GraphError::message)?;
    studio.workspace.create().map_err(GraphError::message)?;
    drop(settle(&mut studio, work));
    // Two empty documents: the same content, and not the same document.
    assert_eq!(studio.build.progress, Progress::Superseded);
    Ok(())
}

#[test]
fn a_canceled_request_says_so_and_an_old_answer_touches_nothing_newer() -> Outcome {
    let mut studio = studio()?;
    let first = studio.admit(false).ok_or("no request was taken")?;
    let old = first.token();
    assert!(studio.admit(false).is_none(), "a second request was taken");
    assert!(studio.status.contains("build is running"));
    drop(studio.update(Message::Build(Msg::Cancel)));
    drop(settle(&mut studio, first));
    assert_eq!(studio.build.progress, Progress::Canceled);

    let second = studio.admit(false).ok_or("no request was taken")?;
    let late = Finished::failed(String::from("late"), None);
    drop(studio.update(Message::Build(Msg::Done(old, Box::new(late)))));
    assert!(
        studio.build.building(),
        "an old answer ended the new request"
    );
    drop(settle(&mut studio, second));
    assert_eq!(studio.build.progress, Progress::Compiled);
    let again = Finished::failed(String::from("twice"), None);
    drop(studio.update(Message::Build(Msg::Done(old + 1, Box::new(again)))));
    assert_eq!(studio.build.progress, Progress::Compiled);
    Ok(())
}

#[test]
fn a_build_asked_before_the_profile_or_the_engine_changed_is_superseded() -> Outcome {
    let mut studio = studio()?;
    pretend_engine(&mut studio, "profile")?;
    let work = studio.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    drop(studio.update(Message::Build(Msg::Profile)));
    drop(studio.update(Message::Build(Msg::Profile)));
    let stopped = Finished {
        canceled: true,
        ..Finished::default()
    };
    drop(studio.conclude(token, stopped));
    assert_eq!(studio.build.progress, Progress::Superseded);
    Ok(())
}

#[test]
fn a_worker_that_is_lost_is_a_failure_and_not_a_cancellation() -> Outcome {
    let mut studio = studio()?;
    let work = studio.admit(false).ok_or("no request was taken")?;
    let lost = Finished::failed(String::from("The work ended without an answer"), None);
    drop(studio.conclude(work.token(), lost));
    assert_eq!(studio.build.progress, Progress::Failed);
    assert!(!studio.build.building());
    assert_eq!(studio.build.lines.len(), 1);
    Ok(())
}

#[test]
fn a_build_without_the_engine_that_was_chosen_says_so_and_starts_nothing() -> Outcome {
    let mut studio = studio()?;
    studio.prefs.engine = Some(std::path::PathBuf::from(
        r"C:\frameworks-no-such-folder\godot.exe",
    ));
    drop(studio.build_front());
    assert_eq!(studio.build.progress, Progress::Failed);
    assert!(!studio.build.building());
    let first = studio.build.lines.first().map(|line| line.text.as_str());
    assert!(
        first.is_some_and(|text| text.contains("chosen in Settings")),
        "{first:?}"
    );
    Ok(())
}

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
    let revision = studio.workspace.source().ok_or("no source")?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Member))));
    drop(studio.update(Message::Build(Msg::Profile)));
    assert!(
        studio.status.contains("being activated"),
        "{}",
        studio.status
    );
    assert_eq!(studio.workspace.source(), Some(revision));
    assert_eq!(studio.build.profile_label(), "Debug  ▾");

    let activated = committal.run();
    let Next::Install(installation) = studio.committed(token, activated) else {
        return Err("not installing");
    };
    assert_eq!(studio.build_label(), "Installing…");
    let Next::Launch(library) = studio.installed(token, installation.run()) else {
        return Err("not launching");
    };
    assert!(library.is_file() && library.starts_with(state.join("sandbox")));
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
