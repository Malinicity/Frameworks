//! Tests that need the engine. `cargo xtask visual` declares that it does not
//! run Godot and leaves this module out; `test` and `verify` run it.
//!
//! The thread of a debug session against a real headless game: what it judges
//! at a breakpoint and what it follows of the game until it closes.

use super::super::traced::Traced;
use super::super::worker::Records;
use super::super::{Arc, Sites};
use super::*;
use crate::studio::build::{Destination, Library, Next};
use crate::studio::draft::Draft;
use crate::studio::welcome::document::tests::{ENGINE, catalog};
use debugger::WaitKind;
use iced::futures::channel::mpsc;
use iced::futures::executor::block_on;
use std::error::Error;
use visual::authoring::{Inherited, Refactor};
use visual::catalog::Form;
use visual::graph::{
    Compare, Condition, Constant, DataType, Edit, Float, Flow, Kind, Literal, Message as Logged,
    NodeId, Pin, Properties, Trigger, Watched,
};

/// The `_ready` of a node the sandbox adds: a loop from 1 to 5 that prints
/// twice a turn, then a signal whose handler waits and prints once more.
pub(super) struct Program {
    pub(super) draft: Draft,
    pub(super) stops: NodeId,
    pub(super) tells: NodeId,
    /// The print after the wait, which runs once the last stop is over.
    pub(super) after: NodeId,
    /// The wait, of no time unless it is given one.
    pause: NodeId,
    /// The graph that holds the nodes.
    pub(super) graph: visual::document::GraphId,
}

impl Program {
    /// Wait a second before `after`, so that the game is in play by then.
    pub(super) fn waits_a_second(&mut self) -> Result<(), Box<dyn Error>> {
        let graph = self.graph;
        let held = self.draft.place(graph, Kind::Literal(DataType::Float))?;
        let second = Edit::Literal(held, Literal::Float(Float::ONE));
        self.draft.edit(graph, second)?;
        let wait = (self.pause, Pin::Seconds);
        self.draft.connect(graph, (held, Pin::Value), wait)?;
        Ok(())
    }
}

pub(super) fn program(catalog: &visual::catalog::Catalog) -> Result<Program, Box<dyn Error>> {
    let mut draft = Draft::new(11)?;
    let class = draft.commit(&Refactor::CreateClass)?.symbol;
    let class = class.ok_or("no class")?;
    let name = String::from("Probe");
    draft.commit(&Refactor::Rename { id: class, name })?;
    let offer = catalog.offer_class("Node").ok_or("no Node")?;
    let base = draft.commit(&Refactor::Take(Box::new(offer)))?.symbol;
    draft.commit(&Refactor::Reparent { class, base })?;
    let found = catalog.member("Node", "_ready", |form| matches!(form, Form::Method { .. }));
    let (owner, member) = found.ok_or("no _ready")?;
    let offer = catalog.offer(owner, member).ok_or("no override")?;
    let inherited = Inherited::Offered(Box::new(offer));
    let made = draft.commit(&Refactor::Override { class, inherited })?;
    let (id, graph) = made.symbol.zip(made.graph).ok_or("no method")?;
    let entry = draft.node(graph, |kind| kind == Kind::Entry(id))?;
    let turns = draft.place(graph, Kind::Flow(Flow::For))?;
    for (pin, value) in [(Pin::First, 1), (Pin::Last, 6)] {
        let held = draft.place(graph, Kind::Literal(DataType::Integer))?;
        draft.edit(graph, Edit::Literal(held, Literal::Integer(value)))?;
        draft.connect(graph, (held, Pin::Value), (turns, pin))?;
    }
    let stops = draft.place(graph, Kind::Print)?;
    let tells = draft.place(graph, Kind::Print)?;
    let owner = Some(class);
    let signal = draft.commit(&Refactor::CreateSignal { owner })?.symbol;
    let signal = signal.ok_or("no signal")?;
    let emit = draft.place(graph, Kind::Emit(signal))?;
    let handler = draft.place(graph, Kind::Handler(signal))?;
    let pause = draft.place(graph, Kind::Delay)?;
    let after = draft.place(graph, Kind::Print)?;
    draft.connect(graph, (entry, Pin::Next), (turns, Pin::Enter))?;
    draft.connect(graph, (turns, Pin::Body), (stops, Pin::Enter))?;
    draft.connect(graph, (stops, Pin::Next), (tells, Pin::Enter))?;
    draft.connect(graph, (turns, Pin::Completed), (emit, Pin::Enter))?;
    draft.connect(graph, (handler, Pin::Next), (pause, Pin::Enter))?;
    draft.connect(graph, (pause, Pin::Completed), (after, Pin::Enter))?;
    let index = Watched::Output {
        node: turns.number(),
        pin: Pin::Index,
    };
    let above = Trigger {
        condition: Some(Condition {
            value: index,
            compare: Compare::Greater,
            against: Constant::Integer(3),
        }),
        ..Trigger::default()
    };
    let told = Trigger {
        log: Some(Logged {
            text: "turn".into(),
            values: vec![index],
        }),
        ..Trigger::default()
    };
    for (node, trigger) in [(stops, above), (tells, told)] {
        let properties = Properties {
            breakpoint: true,
            ..Properties::default()
        };
        draft.edit(graph, Edit::Properties(node, properties))?;
        draft.edit(graph, Edit::Trigger(node, Box::new(trigger)))?;
    }
    Ok(Program {
        draft,
        stops,
        tells,
        after,
        pause,
        graph,
    })
}

/// Build what the studio holds and install it to be run.
fn installed(studio: &mut Studio) -> Result<Arc<Library>, Box<dyn Error>> {
    studio.run.start_waiting();
    let work = studio.admit(true).ok_or("no request was taken")?;
    let token = work.token();
    let finished = work.run();
    let Next::Commit(committal) = studio.conclude(token, finished) else {
        let said = studio.build.lines.iter().map(|line| line.text.as_str());
        return Err(said.collect::<Vec<_>>().join("\n").into());
    };
    let activated = committal.run();
    let Next::Install(installation) = studio.committed(token, activated) else {
        return Err("not installing".into());
    };
    let Next::Launch(library) = studio.installed(token, installation.run()) else {
        return Err("not launching".into());
    };
    Ok(library)
}

#[test]
fn a_session_judges_its_breakpoints_and_reads_the_game_until_it_closes() -> Outcome {
    let state = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-debug-worker");
    let state = std::path::absolute(state)?;
    let program = program(&catalog(ENGINE)?)?;
    let data = program.draft.authoring.snapshot();
    let data = data.map_err(|_| "it did not save")?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    let adopted = studio.workspace.adopt(&data, String::from("probe"), None);
    adopted.map_err(|_| "it was not opened")?;
    studio.build.store = Some(state.join("build"));
    let library = installed(&mut studio)?;
    let product = studio.build.product.clone().ok_or("nothing was built")?;
    let Destination::Run(project::Game::Sandbox(dir)) = &product.settings.destination else {
        return Err("it is not run in the sandbox".into());
    };
    let symbols = product.generation.library().parent();
    let launch = Launch {
        program: product.settings.engine.clone(),
        // Frames pass as fast as they are made; the game ends by itself soon
        // after the wait does, so what it did last is read as it closes.
        arguments: [
            "--headless",
            "--fixed-fps",
            "60",
            "--quit-after",
            "20",
            "--path",
        ]
        .iter()
        .map(Into::into)
        .chain([dir.as_os_str().to_owned()])
        .collect(),
        log: state.join("engine.log"),
        library: Some(library.installed.library().to_path_buf()),
        symbols: vec![symbols.ok_or("no folder")?.to_path_buf()],
        pause: Arc::new(AtomicBool::new(false)),
    };
    studio.run.sites = Arc::new(Sites::new(&product.generated, &product.crate_dir));
    let points = studio.breakpoints();
    assert_eq!(points.len(), 2, "both marked nodes have code");
    let (heard, _passed) = mpsc::channel(4);
    let (notice, _noticed) = mpsc::channel(1);
    let (_marks, changes) = std::sync::mpsc::channel();
    let traced = Traced::new(1, true);
    let records = Records {
        heard,
        changes,
        feed: Arc::clone(&traced.feed),
        notice,
        rules: Arc::clone(&studio.run.rules),
    };
    studio.run.traced = traced;
    let sites = Arc::clone(&studio.run.sites);
    let before = Before::default();
    let library_again = Arc::clone(&library);
    let worker = Handle::start(launch, points, sites, Some(library), before, Some(records))?;
    let next = || -> Result<Event, Box<dyn Error>> {
        let (send, receive) = oneshot::channel();
        if !worker.ask(Command::Resume, send) {
            return Err("the session is gone".into());
        }
        Ok(block_on(receive)?)
    };
    for turn in ["4", "5"] {
        let event = next()?;
        let Event::Stopped {
            stop: Stop::Breakpoint { .. },
            levels,
            ..
        } = &event
        else {
            return Err(format_of(&event).into());
        };
        let level = levels.first().ok_or("no call")?;
        let held = level.readings.iter();
        let mut held = held.filter_map(|reading| reading.value.as_deref());
        assert!(held.any(|value| value == turn), "{:?}", level.readings);
        drop(studio.heard(event));
        let place = studio.run.stopped.as_ref().ok_or("not stopped")?;
        let targets = format_targets(&place.targets);
        assert!(targets.contains(&program.stops), "{:?}", place.targets);
        assert!(!targets.contains(&program.tells), "{:?}", place.targets);
    }
    let event = next()?;
    let exited = matches!(
        &event,
        Event::Stopped {
            stop: Stop::Exited(0),
            ..
        }
    );
    assert!(exited, "{}", format_of(&event));
    drop(studio.heard(event));

    let lines = studio.build.lines.iter().map(|line| line.text.as_str());
    let logged: Vec<&str> = lines.filter(|line| line.starts_with("Log · ")).collect();
    let values: Vec<&str> = logged
        .iter()
        .filter_map(|line| line.rsplit(" = ").next())
        .collect();
    assert_eq!(values, ["1", "2", "3", "4", "5"], "{logged:?}");
    let events = &studio.run.traced.events;
    for kind in [WaitKind::Armed, WaitKind::Resumed] {
        assert!(events.iter().any(|held| held.kind == kind), "{events:?}");
    }
    let profile = studio.run.traced.profile.as_ref().ok_or("no profile")?;
    // Only a look taken after the last stop has the print after the wait.
    let last = profile.nodes.iter().find(|held| {
        let found = studio.run.sites.target_at(held.site);
        format_targets(found.as_slice()).contains(&program.after)
    });
    assert_eq!(last.map(|held| held.cost.calls), Some(1), "{profile:?}");
    drop(worker);
    games_start_apart(&mut studio, library_again, &state)
}

/// Run starts each game it was asked for, numbered, under a session of its
/// own and with its own arguments. A script stands for the engine: it says
/// what it was started with, and opens no window.
fn games_start_apart(studio: &mut Studio, library: Arc<Library>, state: &Path) -> Outcome {
    let engine = state.join("arguments.cmd");
    std::fs::write(&engine, "@echo %*\r\n")?;
    let product = studio.build.product.as_mut().ok_or("nothing was built")?;
    product.settings.engine = engine;
    studio.run.launches = vec![String::from("--server"), String::from("--client \"a b\"")];
    studio.run.start_waiting();
    drop(studio.launch_run(library));
    let games = studio.run.games();
    let numbered: Vec<_> = games
        .iter()
        .map(|game| (game.number, game.selected))
        .collect();
    assert_eq!(numbered, [(1, true), (2, false)]);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    // Each log is made by the thread of its game, once that one starts it.
    let said = |name: &str| match std::fs::read_to_string(state.join(name)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        held => held,
    };
    loop {
        let (first, second) = (said("engine.log")?, said("engine-2.log")?);
        if first.contains("--server") && second.contains("--client") {
            assert!(first.contains(" -- --server"), "{first}");
            assert!(!first.contains("--client"), "{first}");
            assert!(second.contains(" -- --client \"a b\""), "{second}");
            break;
        }
        assert!(std::time::Instant::now() < until, "{first} / {second}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    drop(studio.update(Message::Run(Msg::Stop)));
    assert!(!studio.run.active());
    Ok(())
}

fn format_of(event: &Event) -> String {
    match event {
        Event::Failed(why) => why.clone(),
        Event::Stopped {
            stop, unresolved, ..
        } => {
            let stop = match stop {
                Stop::Breakpoint { .. } => "a breakpoint",
                Stop::Stepped { .. } => "a step",
                Stop::Paused { .. } => "a pause",
                Stop::Exited(_) => "an exit",
            };
            let missing = unresolved.len().to_string();
            [stop, " · unresolved lines: ", &missing].concat()
        }
    }
}

fn format_targets(targets: &[crate::studio::build::Target]) -> Vec<NodeId> {
    targets
        .iter()
        .filter_map(|held| match held {
            crate::studio::build::Target::Node { node, .. } => Some(*node),
            _ => None,
        })
        .collect()
}
