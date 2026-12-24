//! Several games at once, each under a session of its own, driven by the
//! thread that started it.

use crate::fixture::{SAY, installed, launch_of, lines_with};
use crate::support::Outcome;
use debugger::{Breakpoint, Launch, Session, Stop};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::ScopedJoinHandle;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(120);

/// What a game does once all of them are held.
#[derive(Clone, Copy)]
enum Then {
    /// Stay held until told, and then go on to the end.
    Continue,
    Step,
    /// Be ended while held.
    Stop,
}

fn said(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Start a game, hold it at its breakpoint, say where, and wait to be told.
fn game(
    launch: Launch,
    points: Vec<Breakpoint>,
    held: Sender<u32>,
    go: Receiver<()>,
    then: Then,
) -> Result<(), String> {
    let mut debug = Session::launch(&launch).map_err(said)?;
    for point in points {
        debug.add_breakpoint(point).map_err(said)?;
    }
    let stop = debug.run(LIMIT).map_err(said)?;
    let Stop::Breakpoint { frame, .. } = stop else {
        return Err(String::from("it was not held at the breakpoint"));
    };
    held.send(frame.line.ok_or("no line")?).map_err(said)?;
    go.recv_timeout(LIMIT).map_err(said)?;
    match then {
        Then::Stop => return Ok(()),
        Then::Step => {
            let next = debug.step(&[]).map_err(said)?;
            if !matches!(next, Stop::Stepped { .. }) {
                return Err(String::from("it did not step"));
            }
        }
        // What the others did left it where it was.
        Then::Continue => {
            if debug.frame().map_err(said)? != frame {
                return Err(String::from("it moved while it was held"));
            }
        }
    }
    let end = debug.run(LIMIT).map_err(said)?;
    match end {
        Stop::Exited(0) => Ok(()),
        _ => Err(String::from("it did not end well")),
    }
}

fn joined(handle: ScopedJoinHandle<'_, Result<(), String>>) -> Result<(), String> {
    handle
        .join()
        .map_err(|_| String::from("a game's thread ended badly"))?
}

#[test]
fn stepping_or_stopping_one_game_leaves_the_others_as_they_were() -> Outcome {
    let installation = installed("peers", SAY)?;
    let points = lines_with(&installation, "support::print(");
    assert!(!points.is_empty(), "no print node was found");
    let logs = ["peer-server.log", "peer-client.log", "peer-other.log"];
    let mut launches = Vec::new();
    for name in logs {
        let mut launch = launch_of(&installation, None)?;
        launch.log = installation.project.join(name);
        launches.push(launch);
    }
    let read = |name: &str| std::fs::read_to_string(installation.project.join(name)).map_err(said);
    std::thread::scope(|scope| -> Result<(), String> {
        let (held, holding) = channel();
        let mut games = Vec::new();
        let kinds = [Then::Continue, Then::Step, Then::Stop];
        for (launch, then) in launches.into_iter().zip(kinds) {
            let (tell, go) = channel();
            let (points, held) = (points.clone(), held.clone());
            let handle = scope.spawn(move || game(launch, points, held, go, then));
            games.push((tell, handle));
        }
        drop(held);
        // All three are held at once, each on the same line of its own.
        let mut lines = Vec::new();
        for _ in 0..games.len() {
            lines.push(holding.recv_timeout(LIMIT).map_err(said)?);
        }
        lines.dedup();
        if lines.len() != 1 {
            return Err(String::from("they were held at different lines"));
        }
        let mut games = games.into_iter();
        let (first, kept) = games.next().ok_or("no first game")?;
        for (tell, handle) in games {
            tell.send(()).map_err(said)?;
            joined(handle)?;
        }
        if !read("peer-client.log")?.contains("AFTER_SAY") {
            return Err(String::from("the stepped game did not finish"));
        }
        if read("peer-other.log")?.contains("AFTER_SAY") {
            return Err(String::from("the stopped game went on"));
        }
        if read("peer-server.log")?.contains("hello from the graph") {
            return Err(String::from("the held game ran while others did"));
        }
        first.send(()).map_err(said)?;
        joined(kept)
    })?;
    let seen = read("peer-server.log")?;
    assert!(seen.contains("AFTER_SAY"), "{seen}");
    Ok(())
}
