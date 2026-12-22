//! Audit 8.12: an operation of the network made by a compiled graph. One engine
//! is the authority and another joins it twice as the replica; each prints what
//! its own graph heard.

#[path = "graph_members/author.rs"]
#[allow(dead_code, reason = "the game of every declared function")]
mod author;
#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
mod project;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;

use author::Author;
use project::Running;
use std::time::{Duration, Instant};
use support::Outcome;

const NAME: &str = "network-graph";

fn scene(root: &str) -> String {
    [
        "[gd_scene format=3]\n\n[node name=\"Root\" type=\"",
        root,
        "\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
attribute_sets = Array[String]([\"combatant\"])\n\n\
[node name=\"Foe\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Foe\"]\n\
attribute_sets = Array[String]([\"combatant\"])\n",
    ]
    .concat()
}

/// The lines of `said` that the graphs print, in their order.
fn printed(said: &str) -> Vec<&str> {
    const WORDS: &[&str] = &[
        "HOSTING",
        "NO PORT",
        "PEER",
        "ASKED",
        "RAN",
        "FAILED",
        "JOINING",
        "NO HOST",
        "RALLY",
        "DECREE",
        "FOE",
        "run",
        "predict",
        "wait",
        "refused",
        "ACCEPTED",
        "REFUSED",
        "REPLICATED",
    ];
    said.lines().filter(|line| WORDS.contains(line)).collect()
}

/// Wait until `host` has printed `line`.
fn awaited(host: &Running, line: &str) -> Outcome {
    let started = Instant::now();
    loop {
        let said = host.said()?;
        if said.lines().any(|held| held == line) {
            return Ok(());
        }
        if started.elapsed() > Duration::from_secs(60) {
            return Err(["the authority never printed ", line, "\n", &said]
                .concat()
                .into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_graph_asks_the_authority_over_the_network() -> Outcome {
    let library = project::sample()?;
    let ours = [String::from("HostProbe"), String::from("JoinProbe")];
    let catalog = project::catalog(&library, NAME, &ours)?;
    let author = Author::network(&catalog)?;
    let (host, join) = (scene("HostProbe"), scene("JoinProbe"));
    let scenes = [("main.tscn", host.as_str()), ("join.tscn", join.as_str())];
    let project = project::assemble(&author.fixture, &catalog, &library, NAME, &scenes)?;
    let mut host = Running::start(&project, "host.log", &["--max-fps", "60"])?;
    let replica = ["--max-fps", "60", "--quit-after", "240", "res://join.tscn"];
    let joined = awaited(&host, "HOSTING").and_then(|()| {
        let first = Running::start(&project, "join.log", &replica)?.finished()?;
        // The same replica again: a peer that comes back is served like the first.
        let second = Running::start(&project, "again.log", &replica)?.finished()?;
        Ok((first, second))
    });
    let served = host.said();
    host.stop()?;
    let ((first, second), served) = (joined?, served?);
    assert_eq!(
        printed(&served),
        ["HOSTING", "PEER", "ASKED", "RAN", "PEER", "ASKED", "RAN"],
        "{served}"
    );
    let asked = ["JOINING", "RALLY", "wait", "DECREE", "wait", "FOE", "wait"];
    for said in [&first, &second] {
        let lines = printed(said);
        for line in asked {
            assert!(lines.contains(&line), "{line}: {said}");
        }
        let answers: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|line| ["ACCEPTED", "REFUSED"].contains(line))
            .collect();
        // Its own ability; the one only the authority starts; another's entity.
        assert_eq!(answers, ["ACCEPTED", "REFUSED", "REFUSED"], "{said}");
        assert!(lines.contains(&"REPLICATED"), "{said}");
    }
    assert!(!served.contains("SCRIPT ERROR"), "{served}");
    Ok(())
}
