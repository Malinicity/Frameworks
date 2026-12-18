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
    let handle = Handle::start(launch("cmd", &["/c", "exit 3"]), Vec::new())?;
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
    let handle = Handle::start(launch("no-such-program-for-the-game", &[]), Vec::new())?;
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
        target: Target::Node(GraphId::default(), node),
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
    assert_eq!(studio.build.label(studio.workspace.revision()), "Refused");
    drop(studio.update(Message::Run(Msg::Stop)));
    drop(studio.update(Message::Run(Msg::Resume)));
    drop(studio.update(Message::Run(Msg::StepOver)));
    assert_eq!(studio.run.standing, Standing::Idle);
    Ok(())
}
