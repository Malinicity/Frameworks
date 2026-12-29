//! Audit 8.12: an operation of the network made by a compiled graph. One engine
//! is the authority and another joins it as the replica; each prints what its
//! own graph heard. In one game the replica asks, leaves and asks again; in the
//! other the authority starts an ability that the replica sees.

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
#[path = "../../compiler/tests/tables/mod.rs"]
mod tables;

use author::Author;
use builder::{Profile, Store, install};
use compiler::{Input, compile};
use project::Running;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use support::{Made, Outcome};
use tables::{Said, add, seconds, text};
use visual::authoring::Authoring;
use visual::catalog::Catalog;
use visual::graph::Literal;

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

/// The lines the graphs of the request test print.
const ASKING: &[&str] = &[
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

/// The lines of `said` that are among `words`, in their order.
fn printed<'s>(said: &'s str, words: &[&str]) -> Vec<&'s str> {
    said.lines().filter(|line| words.contains(line)).collect()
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
        printed(&served, ASKING),
        ["HOSTING", "PEER", "ASKED", "RAN", "PEER", "ASKED", "RAN"],
        "{served}"
    );
    let asked = ["JOINING", "RALLY", "wait", "DECREE", "wait", "FOE", "wait"];
    for said in [&first, &second] {
        let lines = printed(said, ASKING);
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

/// The abilities the authority starts: `NetExecution` 2 is server initiated.
/// `Beacon` adds 5 to `Attack` and `Call` adds 1, each with a tag of its own.
fn server_initiated(authoring: &Authoring) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let symbols = &mut data.symbols;
    let whole = Literal::Integer;
    add(
        symbols,
        90_000,
        "Attribute",
        &[("Base", seconds(0.0)), ("Meta", Literal::Boolean(false))],
        &[("Attack", vec![("Base", seconds(10.0))])],
    );
    let tags = ["State.Lit", "State.Called"].map(|tag| (tag, vec![]));
    add(symbols, 90_100, "Tag", &[("Note", text(""))], &tags);
    let held = |tag| vec![("Policy", whole(2)), ("Grants", text(tag))];
    add(
        symbols,
        90_200,
        "Effect",
        &[
            ("Policy", whole(0)),
            ("Duration", seconds(0.0)),
            ("Period", seconds(0.0)),
            ("Grants", text("")),
        ],
        &[("Lit", held("State.Lit")), ("Called", held("State.Called"))],
    );
    let change = |effect, amount| -> Said {
        vec![
            ("Effect", text(effect)),
            ("Attribute", text("Attack")),
            ("Amount", seconds(amount)),
        ]
    };
    add(
        symbols,
        90_300,
        "Change",
        &[
            ("Effect", text("")),
            ("Attribute", text("")),
            ("Operation", whole(0)),
            ("Amount", seconds(0.0)),
        ],
        &[("a", change("Lit", 5.0)), ("b", change("Called", 1.0))],
    );
    let ability = |effect| vec![("Effect", text(effect)), ("NetExecution", whole(2))];
    add(
        symbols,
        90_400,
        "Ability",
        &[
            ("Effect", text("")),
            ("Target", whole(0)),
            ("Cost", text("")),
            ("CostAmount", seconds(0.0)),
            ("Cooldown", seconds(0.0)),
            ("CooldownTag", text("")),
            ("Cue", text("")),
            ("NetExecution", whole(0)),
        ],
        &[("Beacon", ability("Lit")), ("Call", ability("Called"))],
    );
    // A table is named apart from the structure of its rows, as the editor names them.
    for held in &mut symbols.contents {
        if held.id.number() >= 90_000 {
            held.name = [&*held.name, "Rows"].concat().into();
        }
    }
    data.next_symbol = 10_000_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

/// The game of the tables above, with no other library beside its own.
fn initiating(catalog: &Catalog, name: &str) -> Made<PathBuf> {
    let author = Author::initiated(catalog)?;
    let authoring = server_initiated(&author.fixture.authoring)?;
    let input = Input::capture(&authoring, |_| None)?.agreeing(catalog, true)?;
    let generated = compile(&input)?;
    let store = Store::open(&project::repository().join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = project::repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    let settings = [
        "config_version=5\n\n[application]\nconfig/name=\"",
        name,
        "\"\nrun/main_scene=\"res://main.tscn\"\n",
    ];
    fs::write(project.join("project.godot"), settings.concat())?;
    for (file, root) in [("main.tscn", "ServeProbe"), ("join.tscn", "WatchProbe")] {
        let scene = [
            "[gd_scene format=3]\n\n[node name=\"Root\" type=\"",
            root,
            "\"]\n\n[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
attribute_sets = Array[String]([\"AttributeRows\"])\n",
        ];
        fs::write(project.join(file), scene.concat())?;
    }
    Ok(project)
}

#[test]
fn an_ability_the_authority_starts_is_seen_by_the_replica() -> Outcome {
    const NAME: &str = "network-initiated";
    const SERVED: &[&str] = &[
        "HOSTING",
        "NO PORT",
        "PEER",
        "STARTED",
        "NOT STARTED",
        "ASKED",
        "RAN",
        "FAILED",
    ];
    const SEEN: &[&str] = &[
        "JOINING",
        "NO HOST",
        "SAW LIT",
        "SAW CALLED",
        "ATTACK SEEN",
        "ATTACK WRONG",
        "HOLDS IT",
        "DOES NOT HOLD IT",
        "CALL",
        "run",
        "predict",
        "wait",
        "refused",
        "PREDICTED",
        "NOT PREDICTED",
        "ACCEPTED",
        "REFUSED",
    ];
    let library = project::sample()?;
    let ours = [String::from("ServeProbe"), String::from("WatchProbe")];
    let catalog = project::catalog(&library, NAME, &ours)?;
    let project = initiating(&catalog, NAME)?;
    let mut host = Running::start(&project, "host.log", &["--max-fps", "60"])?;
    let replica = ["--max-fps", "60", "--quit-after", "240", "res://join.tscn"];
    let joined = awaited(&host, "HOSTING")
        .and_then(|()| Running::start(&project, "join.log", &replica)?.finished());
    let served = host.said();
    host.stop()?;
    let (seen, served) = (joined?, served?);
    assert_eq!(
        printed(&served, SERVED),
        ["HOSTING", "PEER", "STARTED", "ASKED", "RAN"],
        "{served}\n{seen}"
    );
    // The replica never held the first ability: what it saw ran on the authority.
    // What it asked for itself it did not predict, and it sees that too.
    assert_eq!(
        printed(&seen, SEEN),
        [
            "JOINING",
            "SAW LIT",
            "ATTACK SEEN",
            "DOES NOT HOLD IT",
            "CALL",
            "wait",
            "NOT PREDICTED",
            "ACCEPTED",
            "SAW CALLED",
            "ATTACK SEEN",
        ],
        "{seen}\n{served}"
    );
    for said in [&served, &seen] {
        assert!(!said.contains("SCRIPT ERROR"), "{said}");
        assert!(
            !said.lines().any(|line| line.starts_with("ERROR:")),
            "{said}"
        );
    }
    Ok(())
}
