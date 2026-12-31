//! The cues of a `Cue` table in the engine: a graph activates an ability of the
//! tables, whose cue instantiates the scene of its row, where a graph answers
//! as its `CueHooks`. The graph also unbinds and binds the tag and makes the
//! arguments of a cue it plays itself. A row whose scene is not there, or has
//! no `CueNotify` at its root, is said once the game runs.

#[path = "cue_table/author.rs"]
mod author;
#[path = "engine/launch.rs"]
mod launch;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "../../compiler/tests/tables/mod.rs"]
mod tables;

use author::Author;
use builder::{Profile, Store, install};
use compiler::{Input, compile};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use support::{Made, Outcome};
use tables::{add, seconds, text};
use visual::authoring::Authoring;
use visual::catalog::Catalog;
use visual::graph::Literal;

const HOST: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\nwindows.debug.x86_64 = \"res://bin/cue_host.dll\"\n";
const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"cue_table\"\nrun/main_scene=\"res://main.tscn\"\n";
const HERO: &str = "[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n";
const SPARK: &str = "[gd_scene format=3]\n\n[node name=\"Spark\" type=\"CueNotify\"]\n\n\
[node name=\"CueHooks\" type=\"SparkHooks\" parent=\".\"]\n";
const PLAIN: &str = "[gd_scene format=3]\n\n[node name=\"Plain\" type=\"Node\"]\n";

/// What the rows that cannot be bound say, in the order of the table.
const WARNED: &[&str] = &[
    "ERROR: GAS_Core: the scene of cue 'Cue.Gone' is not there: res://gone.tscn",
    "ERROR: GAS_Core: the root of the scene of cue 'Cue.Plain' must be a CueNotify.",
];
/// In order: the cue of the ability, from the scene of the table; nothing once the
/// graph unbinds it; it again once the graph binds it; and a cue placed by hand,
/// told the arguments the graph made.
const SAID: &[&str] = &[
    "START", "SPARKED", "UNBOUND", "BOUND", "SPARKED", "MADE", "SPARKED", "DONE",
];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A library with the classes of the cores, from which the catalog is taken.
fn host() -> Made<PathBuf> {
    let status = Command::new(env!("CARGO"))
        .args(["build", "--locked", "-p", "gas_godot", "--example"])
        .arg("cue_host")
        .current_dir(repository())
        .status()?;
    if !status.success() {
        return Err("the cue host did not build".into());
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| repository().join("target"), PathBuf::from);
    Ok(target.join("debug/examples/cue_host.dll"))
}

fn catalog() -> Made<Catalog> {
    let library = host()?;
    let store = repository().join("target/game-catalog-cue-table");
    let idle = AtomicBool::new(false);
    let engine = match builder::stored(&store, None, &idle).filter(|held| held.current) {
        Some(held) => held.catalog,
        None => builder::refresh(&store, None, &idle)?,
    };
    let project = repository().join("target/game-project-cue-table-catalog");
    launch::clear(&project)?;
    fs::create_dir_all(project.join("bin"))?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("cue_host.gdextension"), HOST)?;
    fs::copy(library, project.join("bin/cue_host.dll"))?;
    let ours = ["Driver", "SparkHooks"].map(String::from);
    let found = builder::refresh_classes(&store, None, (&project, &ours), &engine, &idle)?;
    Ok(engine.joined(&found.catalog))
}

/// The tables of the game: an ability that plays a cue, and three cue rows.
fn declare(authoring: &Authoring) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|error| error.message())?;
    let symbols = &mut data.symbols;
    let whole = Literal::Integer;
    let tags = [
        ("Cue.Spark", vec![]),
        ("Cue.Gone", vec![]),
        ("Cue.Plain", vec![]),
    ];
    add(symbols, 90_000, "Tag", &[("Note", text(""))], &tags);
    add(
        symbols,
        90_100,
        "Effect",
        &[
            ("Policy", whole(0)),
            ("Duration", seconds(0.0)),
            ("Period", seconds(0.0)),
            ("Grants", text("")),
        ],
        &[("Nothing", vec![])],
    );
    add(
        symbols,
        90_200,
        "Ability",
        &[
            ("Effect", text("")),
            ("Target", whole(0)),
            ("Cost", text("")),
            ("CostAmount", seconds(0.0)),
            ("Cooldown", seconds(0.0)),
            ("CooldownTag", text("")),
            ("Cue", text("")),
        ],
        &[(
            "Strike",
            vec![("Effect", text("Nothing")), ("Cue", text("Cue.Spark"))],
        )],
    );
    let row = |name, tag, scene| (name, vec![("Tag", text(tag)), ("Scene", text(scene))]);
    add(
        symbols,
        90_300,
        "Cue",
        &[("Tag", text("")), ("Scene", text(""))],
        &[
            row("Spark", "Cue.Spark", "res://spark.tscn"),
            row("Gone", "Cue.Gone", "res://gone.tscn"),
            row("Plain", "Cue.Plain", "res://plain.tscn"),
        ],
    );
    // A table is named apart from the structure of its rows, as the editor names them.
    for held in &mut data.symbols.contents {
        held.name = [&*held.name, "Rows"].concat().into();
    }
    data.next_symbol = 10_000_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

fn project() -> Made<PathBuf> {
    let catalog = catalog()?;
    let mut author = Author::new(&catalog)?;
    author.hooks()?;
    author.driver()?;
    let authoring = declare(&author.fixture.authoring)?;
    let input = Input::capture(&authoring, |_| None)?.agreeing(&catalog, true)?;
    let generated = compile(&input)?;
    let store = Store::open(&repository().join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join("target/game-project-cue-table");
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    let driver = [
        "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://spark.tscn\" id=\"1\"]\n\n[node name=\"Driver\" type=\"Driver\"]\n\n",
        HERO,
        "\n[node name=\"Placed\" parent=\".\" instance=ExtResource(\"1\")]\n",
    ];
    fs::write(project.join("main.tscn"), driver.concat())?;
    let idle = [
        "[gd_scene format=3]\n\n[node name=\"Idle\" type=\"Node\"]\n\n",
        HERO,
    ];
    fs::write(project.join("idle.tscn"), idle.concat())?;
    fs::write(project.join("spark.tscn"), SPARK)?;
    fs::write(project.join("plain.tscn"), PLAIN)?;
    Ok(project)
}

/// Run `scene` to its end: the errors of the engine, and the lines printed.
fn run(project: &Path, scene: &str) -> Made<(Vec<String>, Vec<String>, String)> {
    let log = project.join("engine.log");
    let sink = fs::File::create(&log)?;
    let mut child = Command::new(launch::godot()?)
        .args(["--headless", "--quit-after", "20", "--path"])
        .arg(project)
        .arg(scene)
        .stdin(Stdio::null())
        .stdout(sink.try_clone()?)
        .stderr(sink)
        .spawn()?;
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > Duration::from_secs(120) {
            child.kill()?;
            child.wait()?;
            return Err("the engine did not finish".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let said = fs::read_to_string(&log)?;
    if !status.success() {
        return Err(said.into());
    }
    let errors = said.lines().filter(|line| line.starts_with("ERROR:"));
    let errors = errors.map(str::to_owned).collect();
    let printed = said.lines().filter(|line| {
        !line.is_empty()
            && !line.starts_with(' ')
            && !line.starts_with("Godot Engine")
            && !line.starts_with("Initialize godot-rust")
            && !line.starts_with("[view] no window:")
            && !line.starts_with("WARNING:")
            && !line.starts_with("ERROR:")
    });
    let printed = printed.map(str::to_owned).collect();
    Ok((errors, printed, said))
}

#[test]
fn the_cues_of_a_table_play_their_scenes_and_graphs_bind_them() -> Outcome {
    let project = project()?;
    let (errors, printed, said) = run(&project, "res://main.tscn")?;
    assert_eq!(errors, WARNED, "in:\n{said}");
    assert_eq!(printed, SAID, "in:\n{said}");
    // With no cue played, the first frame of a component loads the table.
    let (errors, printed, said) = run(&project, "res://idle.tscn")?;
    assert_eq!(errors, WARNED, "in:\n{said}");
    assert!(printed.is_empty(), "in:\n{said}");
    Ok(())
}
