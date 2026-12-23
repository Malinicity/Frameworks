use super::project;
use super::report::Marks;
use super::sites::Sites;
use super::worker::{Before, Command, Event, Handle};
use super::{Msg, Standing};
use crate::studio::trust::SAFE_MODE;
use crate::studio::{Message, Studio};
use debugger::{Launch, Stop};
use iced::futures::channel::oneshot;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

mod imports;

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
        Before::default(),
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

#[test]
fn a_session_whose_grant_is_gone_starts_no_import_and_no_game() -> Outcome {
    let project = std::env::temp_dir().join("frameworks-run-grant");
    std::fs::create_dir_all(&project)?;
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
            warrant: Some(warrant),
        };
        let handle = Handle::start(
            launch("cmd", &["/c", "exit 0"]),
            Vec::new(),
            Arc::<Sites>::default(),
            None,
            before,
            None,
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
            Before::default(),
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
        Before::default(),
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

#[test]
fn a_breakpoint_on_a_state_is_set_wherever_the_state_was_written() -> Outcome {
    use crate::studio::build::Target;
    use crate::studio::contents::{Msg as ContentMsg, TreeMsg};
    use crate::studio::declare::{Act, NewSymbol};
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let say = |studio: &mut Studio, message| {
        drop(studio.update(Message::Content(ContentMsg::Tree(message))));
    };
    let tree = |studio: &mut Studio| {
        drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
        drop(studio.update(Message::Search(String::new())));
        say(studio, TreeMsg::AddState);
        studio.content().map(|held| held.id).ok_or("no tree")
    };
    let step = tree(&mut studio)?;
    tree(&mut studio)?;
    say(&mut studio, TreeMsg::PickRuns(Some(step)));
    drop(studio.update(Message::Declare(Act::Select(step))));
    say(&mut studio, TreeMsg::Open(1));

    let document = studio.workspace.document().ok_or("no document")?;
    let number = document.id().number();
    let input = compiler::Input::capture(document.authoring(), |_| None)?;
    let generated = compiler::compile(&input)?;
    studio.run.sites = Arc::new(Sites::new(&generated, Path::new(r"C:\Work\crate")));
    assert!(studio.breakpoints().is_empty());
    say(&mut studio, TreeMsg::Breakpoint(true));
    let groups = studio.breakpoints();
    // One state, written in its own tree and in the tree that runs it.
    assert_eq!(groups.len(), 1);
    let writings = groups.first().ok_or("no group")?;
    assert_eq!(writings.len(), 2);
    let point = writings.first().and_then(|held| held.first());
    let point = point.ok_or("no line")?;
    let stopped = studio.run.sites.targets(&point.file, point.line);
    let state = Target::State {
        document: number,
        symbol: step,
        state: 1,
    };
    assert_eq!(stopped, [state]);
    // The stop is told in the words of the tree.
    let said = studio.state_title(state);
    assert_eq!(said.as_deref(), Some("StateTree · State"));
    let frame = debugger::Frame {
        thread: 0,
        address: 0,
        function: None,
        file: Some(point.file.clone()),
        line: Some(point.line),
        library: None,
    };
    drop(studio.heard(Event::Stopped {
        stop: Stop::Breakpoint { index: 0, frame },
        instance: None,
        levels: Vec::new(),
        passed: Vec::new(),
        unresolved: Vec::new(),
    }));
    let held = "Stopped · the game is held before the state acts";
    assert_eq!(studio.status, held);
    Ok(())
}

/// A studio with a query, a tree whose child state has a rule and a task that
/// runs it, and a second tree that runs the first.
fn parted()
-> Result<(Studio, compiler::Generated, visual::graph::SymbolId), Box<dyn std::error::Error>> {
    use crate::studio::contents::{Msg as ContentMsg, QueryMsg, TreeMsg};
    use crate::studio::declare::{Act, NewSymbol};
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let say = |studio: &mut Studio, message| {
        drop(studio.update(Message::Content(message)));
    };
    let make = |studio: &mut Studio, kind| {
        drop(studio.update(Message::Declare(Act::Create(kind))));
        drop(studio.update(Message::Search(String::new())));
        studio
            .content()
            .map(|held| held.id)
            .ok_or("nothing was made")
    };
    let query = make(&mut studio, NewSymbol::Query)?;
    say(
        &mut studio,
        ContentMsg::Query(QueryMsg::AddTest("distance")),
    );
    let step = make(&mut studio, NewSymbol::StateTree)?;
    for message in [
        TreeMsg::AddState,
        TreeMsg::AddRule,
        TreeMsg::AddTask("query"),
        TreeMsg::Query(0, query),
    ] {
        say(&mut studio, ContentMsg::Tree(message));
    }
    make(&mut studio, NewSymbol::StateTree)?;
    say(&mut studio, ContentMsg::Tree(TreeMsg::AddState));
    say(&mut studio, ContentMsg::Tree(TreeMsg::PickRuns(Some(step))));
    let document = studio.workspace.document().ok_or("no document")?;
    let input = compiler::Input::capture(document.authoring(), |_| None)?;
    let generated = compiler::compile(&input)?;
    studio.run.sites = Arc::new(Sites::new(&generated, Path::new(r"C:\Work\crate")));
    Ok((studio, generated, step))
}

/// Every generated line that stands for a part, with what the debugger calls it.
fn part_lines(studio: &Studio, generated: &compiler::Generated) -> Vec<(String, u32, String)> {
    let mut out = Vec::new();
    for file in &generated.files {
        for line in (1u32..).take(file.text.lines().count()) {
            for target in studio.run.sites.targets(&file.path, line) {
                if let Some(said) = studio.state_title(target) {
                    out.push((file.path.clone(), line, said));
                }
            }
        }
    }
    out
}

#[test]
fn a_stop_in_a_rule_a_task_or_a_query_test_names_it() -> Outcome {
    let (mut studio, generated, step) = parted()?;
    let lines = part_lines(&studio, &generated);
    let text = |path: &str, line: u32| {
        let file = generated.files.iter().find(|file| file.path == path)?;
        let at = usize::try_from(line).ok()?.checked_sub(1)?;
        file.text.lines().nth(at)
    };
    let said = |wanted: &str| -> Vec<&str> {
        let held = lines.iter().filter(|(_, _, said)| said == wanted);
        held.filter_map(|(path, line, _)| text(path, *line))
            .collect()
    };
    // A rule and a task, in the tree of their own and in the one that runs it.
    let rule = said("StateTree · State · rule 1");
    let asked = rule.iter().filter(|line| line.contains("select.event()"));
    assert_eq!(asked.count(), 2, "{lines:?}");
    let task = said("StateTree · State · task 1");
    let opened = task.iter().filter(|line| line.contains("board.open_duty"));
    assert_eq!(opened.count(), 2, "{task:?}");
    let asked = task.iter().filter(|line| line.contains("Duty::Query"));
    assert_eq!(asked.count(), 2, "{task:?}");
    let test = said("Query · test 1 · Distance");
    assert!(
        test.iter().any(|line| line.contains("distance(")),
        "{test:?}"
    );
    // A rule moved since the game was built is named by where it is now.
    use crate::studio::contents::{Msg as ContentMsg, TreeMsg};
    drop(studio.update(Message::Declare(crate::studio::declare::Act::Select(step))));
    for message in [
        TreeMsg::Open(1),
        TreeMsg::AddRule,
        TreeMsg::ShiftRule(1, true),
    ] {
        drop(studio.update(Message::Content(ContentMsg::Tree(message))));
    }
    let moved = part_lines(&studio, &generated);
    assert!(
        moved
            .iter()
            .any(|(.., said)| said == "StateTree · State · rule 2")
    );
    assert!(!moved.iter().any(|(.., said)| said.ends_with("rule 1")));
    // Parts are no new breakpoints.
    assert!(studio.breakpoints().is_empty());
    Ok(())
}
