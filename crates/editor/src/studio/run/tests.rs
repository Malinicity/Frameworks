use super::project::{self, Site};
use super::worker::{Command, Event, Handle};
use super::{Msg, Standing};
use crate::studio::build::Target;
use crate::studio::{Message, Studio};
use debugger::{Launch, Stop};
use iced::futures::channel::oneshot;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::document::GraphId;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn launch(program: &str, arguments: &[&str]) -> Launch {
    Launch {
        program: PathBuf::from(program),
        arguments: arguments.iter().map(Into::into).collect(),
        log: std::env::temp_dir().join("frameworks-run-worker.log"),
        library: String::from("frameworks_game_"),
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
    let handle = Handle::start(launch("cmd", &["/c", "exit 3"]), Vec::new(), Vec::new())?;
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
fn a_program_that_cannot_start_is_reported_as_a_failure() -> Outcome {
    let handle = Handle::start(
        launch("no-such-program-for-the-game", &[]),
        Vec::new(),
        Vec::new(),
    )?;
    let event = answer(&handle, Command::Resume);
    assert!(matches!(event, Some(Event::Failed(_))), "{event:?}");
    Ok(())
}

#[test]
fn a_stop_is_found_at_the_node_whose_generated_line_it_is_in() -> Outcome {
    let studio = Studio::new().map_err(|error| error.message())?;
    let node = studio
        .session()
        .graph()
        .nodes()
        .next()
        .map(visual::graph::Node::id)
        .ok_or("the sample document has no node")?;
    let at = |file: &str, line: u32| Site {
        file: file.to_owned(),
        line,
        target: Target::Node {
            document: 0,
            graph: GraphId::default(),
            node,
        },
        path: String::new(),
    };
    let sites = [at("src/functions.rs", 18), at("src/classes.rs", 18)];
    assert!(project::node_at(&sites, r"C:\Work\Game\src\Functions.rs", 18).is_some());
    assert!(project::node_at(&sites, r"C:\Work\Game\src\functions.rs", 19).is_none());
    assert!(project::node_at(&sites, r"C:\Work\Game\src\support.rs", 18).is_none());
    Ok(())
}

#[test]
fn run_without_a_compilable_document_gives_up_instead_of_waiting_for_a_build() -> Outcome {
    let mut studio = Studio::new().map_err(|error| error.message())?;
    drop(studio.update(Message::Run(Msg::Start)));
    // The sample document is refused by the compiler, so no build begins.
    assert_eq!(studio.run.standing, Standing::Idle);
    assert!(!studio.build.building());
    assert_eq!(
        studio.build.label(studio.workspace.build_stamp()),
        "Refused"
    );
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
        project::Game::Own(own)
    );
    let bare = folder("bare", Some("[application]\nconfig/name=\"No scene\"\n"))?;
    let refused = project::game_of(Some(bare.into_os_string()), sandbox.clone());
    assert_eq!(
        refused,
        Err(String::from("The project has no main scene to run"))
    );
    let missing = project::game_of(Some(folder("none", None)?.into_os_string()), sandbox);
    assert!(missing.is_err());
    Ok(())
}

#[test]
fn registering_the_library_keeps_what_the_project_already_listed_and_does_it_once() -> Outcome {
    let dir = folder("listed", Some(""))?;
    let file = dir.join(".godot/extension_list.cfg");
    std::fs::write(&file, "res://other.gdextension")?;
    project::list(&dir)?;
    project::list(&dir)?;
    assert_eq!(
        std::fs::read_to_string(file)?,
        "res://other.gdextension\nres://frameworks_game.gdextension\n"
    );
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
