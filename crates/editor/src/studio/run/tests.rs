use super::project;
use super::report::Marks;
use super::sites::Sites;
use super::worker::{Before, Command, Event, Handle};
use super::{Msg, Place, Standing};
use crate::storage::tests::Scratch;
use crate::studio::trust::SAFE_MODE;
use crate::studio::{Message, Studio};
use debugger::{Launch, Stop};
use iced::futures::channel::oneshot;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

mod debugged;
mod imports;
mod recorded;
mod states;
mod unattended;
mod with_engine;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn launch(program: &str, arguments: &[&str]) -> Launch {
    Launch {
        program: PathBuf::from(program),
        arguments: arguments.iter().map(Into::into).collect(),
        // Nothing reads it, so it goes to the null device and leaves no file.
        log: PathBuf::from("/dev/null"),
        library: None,
        pause: Arc::new(AtomicBool::new(false)),
    }
}

fn answer(handle: &Handle, command: Command) -> Option<Event> {
    let (send, receive) = oneshot::channel();
    if !handle.ask(command, send) {
        return None;
    }
    iced::futures::executor::block_on(receive).ok()
}

#[test]
fn a_game_that_ends_is_reported_with_its_exit_code_and_the_session_closes() -> Outcome {
    let scratch = Scratch::named("run-exit")?;
    let game = crate::storage::tests::fake_engine(scratch.path(), "std::process::exit(3);")?;
    let game = game.to_str().ok_or("the folder has no name")?;
    let handle = Handle::start(
        launch(game, &[]),
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        Before::default(),
        None,
    )?;
    let event = answer(&handle, Command::Resume);
    assert!(
        matches!(
            event,
            Some(Event::Stopped {
                stop: Stop::Exited(3),
                ..
            })
        ),
        "{event:?}"
    );
    // The worker has ended: nothing is left to answer another request.
    assert!(answer(&handle, Command::Resume).is_none());
    Ok(())
}

#[test]
fn a_session_whose_grant_is_gone_starts_no_import_and_no_game() -> Outcome {
    let scratch = Scratch::named("run-grant")?;
    let project = scratch.path().to_path_buf();
    std::fs::write(project.join("project.godot"), "config_version=5\n")?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.choose_project(Some(project.clone()));
    for import in [None, Some(project)] {
        studio.withhold(false);
        studio.allow_project()?;
        let warrant = studio.admitted().ok_or("not allowed")?;
        let file = studio.preferences.take().ok_or("no preferences")?;
        std::fs::remove_file(file)?;
        let before = Before {
            import,
            shared: false,
            warrant: Some(warrant),
        };
        let handle = Handle::start(
            launch("/usr/bin/true", &[]),
            Vec::new(),
            Arc::<Sites>::default(),
            None,
            before,
            None,
        )?;
        let event = answer(&handle, Command::Resume);
        assert!(
            matches!(&event, Some(Event::Failed(why)) if why == SAFE_MODE),
            "{event:?}"
        );
    }
    Ok(())
}

#[test]
fn a_program_that_cannot_start_is_reported_as_a_failure() -> Outcome {
    let handle = Handle::start(
        launch("no-such-program-for-the-game", &[]),
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        Before::default(),
        None,
    )?;
    let event = answer(&handle, Command::Resume);
    assert!(matches!(event, Some(Event::Failed(_))), "{event:?}");
    Ok(())
}

#[test]
fn run_without_a_compilable_document_gives_up_instead_of_waiting_for_a_build() -> Outcome {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.workspace.create().map_err(|error| error.message())?;
    drop(studio.update(Message::Add(visual::graph::Kind::Branch)));
    let scratch = Scratch::named("run-refused")?;
    let engine = scratch.file("engine");
    std::fs::write(&engine, "")?;
    studio.prefs.engine = Some(engine);
    studio.run.start_waiting();
    let work = studio.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    drop(studio.conclude(token, work.run()));
    // The compiler refuses a node outside a function, so no build begins.
    assert_eq!(studio.run.standing, Standing::Idle);
    assert!(!studio.build.building());
    assert_eq!(studio.build_label(), "Refused");
    drop(studio.update(Message::Run(Msg::Stop)));
    drop(studio.update(Message::Run(Msg::Resume)));
    for step in [Msg::StepOver, Msg::StepInto, Msg::StepOut] {
        drop(studio.update(Message::Run(step)));
        assert_eq!(studio.run.standing, Standing::Idle);
    }
    Ok(())
}

fn folder(
    base: &Scratch,
    name: &str,
    settings: Option<&str>,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let dir = base.file(name);
    std::fs::create_dir_all(dir.join(".godot"))?;
    if let Some(text) = settings {
        std::fs::write(dir.join("project.godot"), text)?;
    }
    Ok(dir)
}

#[test]
fn run_starts_the_project_that_is_named_and_the_sandbox_only_when_none_is() -> Outcome {
    let sandbox = PathBuf::from("sandbox");
    assert_eq!(
        project::game_of(None, sandbox.clone())?,
        project::Game::Sandbox(sandbox.clone())
    );
    let games = Scratch::named("game")?;
    let own = folder(
        &games,
        "own",
        Some("[application]\nrun/main_scene=\"res://main.tscn\"\n"),
    )?;
    assert_eq!(
        project::game_of(Some(own.clone().into_os_string()), sandbox.clone())?,
        project::Game::Own(builder::Project::capture(&own)?)
    );
    let settings = "[application]\nconfig/name=\"No scene\"\n";
    let bare = folder(&games, "bare", Some(settings))?;
    // One without a main scene can be built, and Run says what is missing.
    let built = project::game_of(Some(bare.into_os_string()), sandbox.clone())?;
    assert!(built.lacks().is_some_and(|why| why.contains("main scene")));
    let none = folder(&games, "none", None)?;
    let missing = project::game_of(Some(none.into_os_string()), sandbox);
    assert!(missing.is_err());
    Ok(())
}

#[test]
fn a_main_scene_counts_only_when_the_application_section_names_one() -> Outcome {
    let sandbox = PathBuf::from("sandbox");
    let games = Scratch::named("game")?;
    for (name, settings) in [
        ("empty", "[application]\nrun/main_scene=\"\"\n"),
        (
            "elsewhere",
            "[rendering]\nrun/main_scene=\"res://main.tscn\"\n",
        ),
        (
            "comment",
            "[application]\n; run/main_scene=\"res://main.tscn\"\n",
        ),
        ("scheme", "[application]\nrun/main_scene=\"res://\"\n"),
    ] {
        let dir = folder(&games, name, Some(settings))?;
        let game = project::game_of(Some(dir.into_os_string()), sandbox.clone())?;
        assert!(game.lacks().is_some(), "{name} was accepted");
    }
    let text = "[application]\r\nrun/main_scene=\"uid://c8y2\"\r\n";
    let dir = folder(&games, "uid", Some(text))?;
    let game = project::game_of(Some(dir.clone().into_os_string()), sandbox)?;
    assert_eq!(game.lacks(), None);
    assert_eq!(game, project::Game::Own(builder::Project::capture(&dir)?));
    assert_eq!(std::fs::read_to_string(dir.join("project.godot"))?, text);
    Ok(())
}

#[test]
fn a_step_is_a_command_only_while_the_game_is_stopped() -> Outcome {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    for command in [Command::Over, Command::Into, Command::Out] {
        assert!(studio.run.worker.is_none());
        drop(studio.update(Message::Run(match command {
            Command::Over => Msg::StepOver,
            Command::Into => Msg::StepInto,
            _ => Msg::StepOut,
        })));
        assert!(!studio.run.stopped_now());
    }
    Ok(())
}

#[test]
fn the_instances_that_reached_a_breakpoint_are_listed_once_and_one_can_be_selected() -> Outcome {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    for instance in [7, 9, 7, 7, 9] {
        studio.run.saw(instance);
    }
    assert_eq!(studio.run.instances, [7, 9]);
    drop(studio.update(Message::Run(Msg::Instance(Some(9)))));
    assert_eq!(studio.run.only, Some(9));
    drop(studio.update(Message::Run(Msg::Instance(None))));
    assert_eq!(studio.run.only, None);
    // A game that ends takes its instances with it.
    drop(studio.update(Message::Run(Msg::Instance(Some(7)))));
    studio.run.end();
    assert!(studio.run.instances.is_empty());
    assert_eq!(studio.run.only, None);
    for instance in 0..100 {
        studio.run.saw(instance);
    }
    assert_eq!(studio.run.instances.len(), super::INSTANCES);
    assert_eq!(studio.run.instances.last(), Some(&99));
    Ok(())
}

#[test]
fn a_stop_outside_the_code_of_a_node_is_not_reported_before_a_node() {
    let place = Place {
        reason: "Paused",
        function: None,
        position: None,
        instance: None,
        targets: Vec::new(),
    };
    assert_eq!(
        place.held(),
        "Stopped · the game is held outside the code of a node"
    );
}

#[test]
fn a_game_that_goes_on_is_no_longer_reported_as_held() -> Outcome {
    let held = "Stopped · the game is held before the node acts";
    for command in [
        Msg::Resume,
        Msg::Start,
        Msg::StepOver,
        Msg::StepInto,
        Msg::StepOut,
    ] {
        let mut studio = Studio::new().map_err(|error| error.message())?;
        studio.run.worker = Some(Handle::start(
            launch("/usr/bin/true", &[]),
            Vec::new(),
            Arc::<Sites>::default(),
            None,
            Before::default(),
            None,
        )?);
        studio.run.standing = Standing::Stopped;
        studio.status = held;
        drop(studio.update(Message::Run(command)));
        assert_eq!(studio.run.standing, Standing::Running);
        assert_eq!(studio.status, "Running · the game was resumed");
    }
    Ok(())
}

#[test]
fn a_breakpoint_toggled_while_the_game_runs_is_sent_to_it() -> Outcome {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let document = studio.workspace.document().ok_or("no document")?;
    let input = compiler::Input::capture(document.authoring(), |_| None)?;
    let generated = compiler::compile(&input)?;
    studio.run.sites = Arc::new(Sites::new(&generated, Path::new("/work/crate")));
    let mut handle = Handle::start(
        launch("/usr/bin/true", &[]),
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        Before::default(),
        None,
    )?;
    let (send, sent) = std::sync::mpsc::channel();
    handle.marks = Some(Marks::new(send, Vec::new()));
    studio.run.worker = Some(handle);
    studio.arm_breakpoints();
    assert!(sent.try_recv().is_err(), "nothing changed");
    drop(studio.update(Message::SetBreakpoint(true)));
    studio.arm_breakpoints();
    assert!(!sent.try_recv()?.is_empty());
    studio.arm_breakpoints();
    assert!(sent.try_recv().is_err(), "the same ones are not sent twice");
    drop(studio.update(Message::SetBreakpoint(false)));
    studio.arm_breakpoints();
    assert!(sent.try_recv()?.is_empty());
    Ok(())
}
