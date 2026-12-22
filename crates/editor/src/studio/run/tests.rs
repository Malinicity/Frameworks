use super::project;
use super::report::Marks;
use super::sites::Sites;
use super::worker::{Command, Event, Handle};
use super::{Msg, Standing};
use crate::studio::{Message, Studio};
use debugger::{Launch, Stop};
use iced::futures::channel::oneshot;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn launch(program: &str, arguments: &[&str]) -> Launch {
    Launch {
        program: PathBuf::from(program),
        arguments: arguments.iter().map(Into::into).collect(),
        log: std::env::temp_dir().join("frameworks-run-worker.log"),
        library: None,
        symbols: Vec::new(),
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
    let handle = Handle::start(
        launch("cmd", &["/c", "exit 3"]),
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        None,
        None,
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

/// An empty folder of the temporary one.
fn emptied(name: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

const DOT: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"><rect width=\"4\" height=\"4\"/></svg>\n";

/// A project whose main scene shows `dot.svg`.
const PICTURED: [(&str, &str); 3] = [
    (
        "project.godot",
        "[application]\nrun/main_scene=\"res://main.tscn\"\n",
    ),
    (
        "main.tscn",
        "[gd_scene format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://dot.svg\" id=\"1\"]\n\n[node name=\"Main\" type=\"Sprite2D\"]\ntexture = ExtResource(\"1\")\n",
    ),
    ("dot.svg", DOT),
];

fn logged(program: &str, arguments: &[&str], log: &Path) -> Launch {
    Launch {
        log: log.to_path_buf(),
        ..launch(program, arguments)
    }
}

/// Run the project as Run does: imported first when the builder says so.
fn played(engine: &str, project: &Path) -> Result<Option<Event>, Box<dyn std::error::Error>> {
    let log = std::env::temp_dir().join("frameworks-run-played.log");
    played_to(engine, project, &log)
}

/// As [`played`], with what the game says written to `log`.
fn played_to(
    engine: &str,
    project: &Path,
    log: &Path,
) -> Result<Option<Event>, Box<dyn std::error::Error>> {
    let path = project.to_str().ok_or("the folder has no name")?;
    let import = builder::never_imported(project).then(|| project.to_path_buf());
    let handle = Handle::start(
        logged(
            engine,
            &["--headless", "--path", path, "--quit-after", "3"],
            log,
        ),
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        import,
        None,
        None,
    )?;
    Ok(answer(&handle, Command::Resume))
}

/// A project whose import Godot has not finished has no picture to give its
/// game, with or without the folder Godot makes for what it imports.
#[test]
fn a_project_never_imported_is_imported_before_its_game_starts() -> Outcome {
    let engine = std::env::var("GDRUST_GODOT_BIN")?;
    for partial in [false, true] {
        let name = if partial {
            "frameworks-run-partial"
        } else {
            "frameworks-run-unimported"
        };
        let project = emptied(name)?;
        for (name, text) in PICTURED {
            std::fs::write(project.join(name), text)?;
        }
        if partial {
            std::fs::create_dir_all(project.join(".godot/imported"))?;
        }
        assert!(builder::never_imported(&project), "partial: {partial}");
        let record = project.join(".godot/frameworks-import-ready");
        let mut written = None;
        for _ in 0..2 {
            let event = played(&engine, &project)?;
            assert!(
                matches!(
                    event,
                    Some(Event::Stopped {
                        stop: Stop::Exited(0),
                        ..
                    })
                ),
                "partial: {partial}, {event:?}"
            );
            assert!(!builder::never_imported(&project));
            // The second run imports nothing and leaves the record alone.
            let now = std::fs::metadata(&record)?.modified()?;
            assert_eq!(*written.get_or_insert(now), now);
        }
        std::fs::remove_dir_all(&project)?;
    }
    Ok(())
}
#[test]
fn a_project_that_cannot_be_imported_is_reported_and_its_game_does_not_start() -> Outcome {
    let project = emptied("frameworks-run-refused-import")?;
    let handle = Handle::start(
        launch("no-such-program-for-the-game", &[]),
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        Some(project.clone()),
        None,
        None,
    )?;
    let event = answer(&handle, Command::Resume);
    assert!(
        matches!(&event, Some(Event::Failed(why)) if why.starts_with("Godot could not import")),
        "{event:?}"
    );
    assert!(builder::never_imported(&project));
    std::fs::remove_dir_all(&project)?;
    Ok(())
}

/// Godot ends well after losing a file: the game waits until the file is good.
#[test]
fn a_broken_picture_stops_every_run_until_it_is_repaired() -> Outcome {
    let engine = std::env::var("GDRUST_GODOT_BIN")?;
    let project = emptied("frameworks-run-broken-svg")?;
    for (name, text) in PICTURED {
        std::fs::write(project.join(name), text)?;
    }
    std::fs::write(project.join("dot.svg"), "not an svg")?;
    let log = project.join("game.log");
    // The first run and a second one with nothing changed.
    for turn in 0..2 {
        let event = played_to(&engine, &project, &log)?;
        assert!(
            matches!(&event, Some(Event::Failed(why)) if why.starts_with("Godot could not import")),
            "turn {turn}: {event:?}"
        );
        assert!(builder::never_imported(&project), "turn {turn}");
        assert!(!log.exists(), "turn {turn}: the game was started");
    }
    std::fs::write(project.join("dot.svg"), DOT)?;
    let event = played_to(&engine, &project, &log)?;
    assert!(
        matches!(
            event,
            Some(Event::Stopped {
                stop: Stop::Exited(0),
                ..
            })
        ),
        "{event:?}"
    );
    assert!(!builder::never_imported(&project));
    let said = std::fs::read_to_string(&log)?;
    assert!(!said.contains("ERROR:"), "{said}");
    // The control: with the imported picture gone the same game says it did not load.
    std::fs::remove_dir_all(project.join(".godot/imported"))?;
    let handle = Handle::start(
        logged(
            &engine,
            &[
                "--headless",
                "--path",
                project.to_str().ok_or("the folder has no name")?,
                "--quit-after",
                "3",
            ],
            &log,
        ),
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        None,
        None,
        None,
    )?;
    answer(&handle, Command::Resume);
    let said = std::fs::read_to_string(&log)?;
    assert!(said.contains("ERROR:"), "{said}");
    std::fs::remove_dir_all(&project)?;
    Ok(())
}

/// Each negative costs the processes of the import and never one of the game.
#[cfg(windows)]
#[test]
fn a_refused_import_asks_the_engine_and_never_starts_the_game() -> Outcome {
    let cases = [
        (
            "lost",
            "echo ERROR: Failed to import dot.svg 1>&2\r\nexit /b 0\r\n",
            1,
        ),
        ("crashed", "exit /b 1\r\n", 2),
    ];
    for (name, end, processes) in cases {
        let project = emptied(&["frameworks-run-counted-", name].concat())?;
        let engine = project.join("engine.cmd");
        std::fs::write(
            &engine,
            ["@echo off\r\n>> \"%~3\\tries\" echo %4\r\n", end].concat(),
        )?;
        let engine = engine.to_str().ok_or("the folder has no name")?;
        let log = project.join("game.log");
        let event = played_to(engine, &project, &log)?;
        assert!(
            matches!(&event, Some(Event::Failed(why)) if why.starts_with("Godot could not import")),
            "{name}: {event:?}"
        );
        let asked = std::fs::read_to_string(project.join("tries"))?;
        assert_eq!(asked.lines().count(), processes, "{name}: {asked}");
        assert!(
            asked.lines().all(|line| line.trim() == "--import"),
            "{asked}"
        );
        assert!(!log.exists(), "{name}: the game was started");
        std::fs::remove_dir_all(&project)?;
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
        None,
        None,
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
    let engine = std::env::temp_dir().join("frameworks-run-refused.cmd");
    std::fs::write(&engine, "@exit /b 1\r\n")?;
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

fn folder(name: &str, settings: Option<&str>) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(["frameworks-game-", name].concat());
    drop(std::fs::remove_dir_all(&dir));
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
    let own = folder(
        "own",
        Some("[application]\nrun/main_scene=\"res://main.tscn\"\n"),
    )?;
    assert_eq!(
        project::game_of(Some(own.clone().into_os_string()), sandbox.clone())?,
        project::Game::Own(builder::Project::capture(&own)?)
    );
    let bare = folder("bare", Some("[application]\nconfig/name=\"No scene\"\n"))?;
    // One without a main scene can be built, and Run says what is missing.
    let built = project::game_of(Some(bare.into_os_string()), sandbox.clone())?;
    assert!(built.lacks().is_some_and(|why| why.contains("main scene")));
    let missing = project::game_of(Some(folder("none", None)?.into_os_string()), sandbox);
    assert!(missing.is_err());
    Ok(())
}

#[test]
fn a_main_scene_counts_only_when_the_application_section_names_one() -> Outcome {
    let sandbox = PathBuf::from("sandbox");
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
        let dir = folder(name, Some(settings))?;
        let game = project::game_of(Some(dir.into_os_string()), sandbox.clone())?;
        assert!(game.lacks().is_some(), "{name} was accepted");
    }
    let text = "[application]\r\nrun/main_scene=\"uid://c8y2\"\r\n";
    let dir = folder("uid", Some(text))?;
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
            launch("cmd", &["/c", "exit 0"]),
            Vec::new(),
            Arc::<Sites>::default(),
            None,
            None,
            None,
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
    studio.run.sites = Arc::new(Sites::new(&generated, Path::new(r"C:\Work\crate")));
    let mut handle = Handle::start(
        launch("cmd", &["/c", "exit 0"]),
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        None,
        None,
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
