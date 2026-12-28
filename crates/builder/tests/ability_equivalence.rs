//! Canon 16.3: the same abilities as compiled graphs and as Rust in one game,
//! on one world and one core, put through attack, healing, area, cost and
//! cooldown, buffs, latent waits, cancellation, a passive, events, a refused
//! target, cues, turns and a network. The handwritten half is a
//! `rust_modules` folder, built as that of any project; it compares what the two
//! sides are told and read, and says so part by part.

#[path = "ability_equivalence/graphs.rs"]
mod graphs;
#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod project;
#[path = "../../compiler/tests/abilities/slash.rs"]
#[allow(dead_code, reason = "the graphs of another test")]
mod slash;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "../../compiler/tests/tables/mod.rs"]
mod tables;

use builder::{MODULES, Profile, Store, install};
use compiler::{Input, compile};
use project::{Running, repository};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use support::{Made, Outcome};

const NAME: &str = "ability-equivalence";
const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"ability_equivalence\"\nrun/main_scene=\"res://main.tscn\"\n";

/// The handwritten half, by the file of the module each part is.
const TWIN: [(&str, &str); 7] = [
    ("mod.rs", include_str!("ability_equivalence/twin/mod.rs")),
    ("net.rs", include_str!("ability_equivalence/twin/net.rs")),
    ("ops.rs", include_str!("ability_equivalence/twin/ops.rs")),
    (
        "record.rs",
        include_str!("ability_equivalence/twin/record.rs"),
    ),
    ("rust.rs", include_str!("ability_equivalence/twin/rust.rs")),
    (
        "scout.rs",
        include_str!("ability_equivalence/twin/scout.rs"),
    ),
    (
        "script.rs",
        include_str!("ability_equivalence/twin/script.rs"),
    ),
];

/// Every comparison and check the local game must say holds.
const LOCAL: [&str; 40] = [
    "attack_hurts",
    "attack_pays",
    "same attack",
    "cooldown_refuses",
    "cost_refuses",
    "same cost and cooldown",
    "no_target_is_refused",
    "immune_target_is_cancelled",
    "immune_target_is_unhurt",
    "rejection_takes_nothing",
    "same target rejection",
    "heal_heals",
    "heal_pays",
    "same heal",
    "buff_raises",
    "debuff_lowers",
    "buff_ends",
    "debuff_ends",
    "same buff and debuff",
    "turn_cooldown_refuses",
    "turn_cooldown_ends",
    "same turns",
    "area_hurts_the_near",
    "area_hurts_the_far",
    "same area",
    "charge_lands",
    "charge_adds_its_cue_twice",
    "charge_removes_both",
    "same latent task and looping cue",
    "cancelled_does_no_damage",
    "cancel_removes_the_cue",
    "same cancellation",
    "passive_regenerates",
    "passive_ends_with_its_grant",
    "same passive",
    "granted_ability_runs",
    "same granted",
    "waits_all_answered",
    "declined_heals",
    "waits_end",
];
const LAST: [&str; 4] = [
    "same waits and declined confirmation",
    "removal_stops_the_cue",
    "removal_ends_the_run",
    "same teardown",
];

/// Three actors a side, the graph side first.
fn scene(mode: i64) -> String {
    let mut out = [
        "[gd_scene format=3]\n\n[node name=\"Twin\" type=\"Twin\"]\nmode = ",
        &mode.to_string(),
        "\n",
    ]
    .concat();
    for side in ["Graph", "Code"] {
        out.push_str(&["\n[node name=\"", side, "\" type=\"Node\" parent=\".\"]\n"].concat());
        for role in ["Hero", "Foe", "Far"] {
            out.push_str(
                &[
                    "\n[node name=\"",
                    role,
                    "\" type=\"Node\" parent=\"",
                    side,
                    "\"]\n\n[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"",
                    side,
                    "/",
                    role,
                    "\"]\nattribute_sets = Array[String]([\"AttributeRows\"])\n",
                ]
                .concat(),
            );
        }
        if mode == 0 {
            out.push_str(
                &[
                    "\n[node name=\"Scout\" type=\"Scout\" parent=\"",
                    side,
                    "\"]\n",
                ]
                .concat(),
            );
        }
    }
    out
}

/// The project: the handwritten half beside the graphs, built into one library.
fn game() -> Made<PathBuf> {
    let project = repository().join(["target/game-project-", NAME].concat());
    launch::clear(&project)?;
    let modules = project.join(MODULES).join("twin");
    fs::create_dir_all(&modules)?;
    for (name, text) in TWIN {
        fs::write(modules.join(name), text)?;
    }
    let authoring = graphs::game()?;
    let input = Input::capture(&authoring, |_| None)?;
    let generated = compile(&input)?;
    let store = Store::open(&repository().join("target/game-store-debug"))?.with_project(&project);
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    for (file, mode) in [("main.tscn", 0), ("host.tscn", 1), ("join.tscn", 2)] {
        fs::write(project.join(file), scene(mode))?;
    }
    Ok(project)
}

fn said_ok(said: &str, receipts: &[&str]) {
    let errors: Vec<&str> = said.lines().filter(|l| l.starts_with("ERROR:")).collect();
    assert!(errors.is_empty(), "{errors:?}\n{said}");
    assert!(!said.lines().any(|line| line.starts_with("FAIL")), "{said}");
    for receipt in receipts {
        let expected = ["ok ", receipt].concat();
        assert!(
            said.lines().any(|line| line == expected),
            "missing {receipt}\n{said}"
        );
    }
}

fn local(project: &Path) -> Outcome {
    // A tenth of a second of the game per frame, so the delays are exact.
    let args = ["--fixed-fps", "10", "--quit-after", "200"];
    let said = Running::start(project, "engine.log", &args)?.finished()?;
    said_ok(&said, &LOCAL);
    said_ok(&said, &LAST);
    assert!(said.lines().any(|line| line == "PASSED"), "{said}");
    Ok(())
}

/// Wait until the authority has printed `line`.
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

fn networked(project: &Path) -> Outcome {
    let mut host = Running::start(project, "host.log", &["--max-fps", "60", "res://host.tscn"])?;
    let replica = ["--max-fps", "60", "--quit-after", "600", "res://join.tscn"];
    let joined = awaited(&host, "HOSTING")
        .and_then(|()| Running::start(project, "join.log", &replica)?.finished())
        .and_then(|said| awaited(&host, "HOST DONE").map(|()| said));
    let served = host.said();
    host.stop()?;
    let (joined, served) = (joined?, served?);
    said_ok(&served, &["network opens", "same on the authority"]);
    said_ok(
        &joined,
        &[
            "network opens",
            "predicted_is_accepted",
            "server_only_is_refused",
            "replicated_health",
            "same on the replica",
        ],
    );
    Ok(())
}

#[test]
fn the_graphs_and_their_twins_in_rust_live_the_same() -> Outcome {
    let project = game()?;
    local(&project)?;
    networked(&project)
}
