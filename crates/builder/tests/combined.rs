//! A combined game, exported: handwritten Rust and compiled graphs in the one
//! library of the game, on one world, with state trees and queries, packaged by
//! the engine's exporter and run on its own in both profiles.
//!
//! The handwritten half is the `rust_modules` folder of
//! `examples/combined_sample`, built the way the product builds that of any
//! project. Its class is offered to the graph by synchronising the catalogue of
//! a project that holds the built library.
//!
//! It needs the engine and the official export templates, under
//! `target/templates` or where `FRAMEWORKS_AOT_TEMPLATES` says. Without them
//! it fails: an export that was not made is not an export that passed.

#[path = "combined/author.rs"]
mod author;
#[path = "engine/launch.rs"]
mod launch;
#[path = "export/pack.rs"]
mod pack;
#[path = "graph_members/project.rs"]
#[allow(dead_code, reason = "this game is exported, not run from its project")]
mod project;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
/// What the packaging helpers ask of the engine tests.
mod engine {
    pub use crate::project::repository;
}

use builder::{MODULES, Profile, Store, StoreError, install};
use compiler::{Generated, Input, compile};
use project::repository;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use support::{Made, Outcome};
use visual::catalog::Catalog;

const NAME: &str = "combined";
const SCENE: &str = include_str!("../../../examples/combined_sample/main.tscn");
const PROJECT: &str = "config_version=5\n\n[application]\nconfig/name=\"Combined sample\"\nrun/main_scene=\"res://main.tscn\"\n";

/// Every receipt the game must give; a receipt that was not asked is not a pass.
const RECEIPTS: [&str; 25] = [
    "the_graph_calls_handwritten",
    "both_pairs_start_alike",
    "graph_strike_lands",
    "hand_strike_lands",
    "graph_pair_paid_and_hurt",
    "both_routes_left_the_same",
    "hand_is_refused_by_the_graph_cooldown",
    "graph_is_refused_by_the_hand_cooldown",
    "refusals_took_nothing",
    "the_scout_in_3d_starts_looking",
    "the_scout_in_2d_starts_looking",
    "the_tree_starts",
    "a_state_opens_a_dialogue",
    "the_event_is_taken",
    "an_event_interrupts_the_dialogue",
    "the_state_grants_its_tag",
    "a_save_changes_nothing",
    "the_state_opens_it_again",
    "the_record_is_restored",
    "the_restore_lands_where_it_saved",
    "the_restore_costs_nothing",
    "both_queries_found_places",
    "the_wall_hides_points_in_3d",
    "bodies_hide_points_in_2d",
    "combined_sample_passed",
];

/// The project of the example, whose modules the builder takes.
fn home() -> PathBuf {
    repository().join("examples/combined_sample")
}

fn compiled(catalog: &Catalog) -> Made<Generated> {
    let authoring = author::game(catalog)?;
    let input = Input::capture(&authoring, |_| None)?;
    let input = input.agreeing(catalog, true)?;
    Ok(compile(&input)?)
}

/// What Sync Project Catalog offers once the game's own library, built from
/// `first`, is in a project: the classes of its cores and of its modules.
fn synced(first: &Generated) -> Made<Catalog> {
    let idle = AtomicBool::new(false);
    let store = Store::open(&repository().join("target/game-store-debug"))?.with_project(&home());
    let built = store.build(first, Profile::Debug, &idle)?;
    let project = repository().join("target/combined-sync");
    launch::clear(&project)?;
    fs::create_dir_all(&project)?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), PROJECT)?;
    let kept = repository().join(["target/game-catalog-", NAME].concat());
    let engine = builder::stored(&kept, None, &idle).ok_or("no engine catalogue")?;
    let engine = engine.catalog;
    let ours = [String::from("Duel")];
    let found = builder::refresh_classes(&kept, None, (&project, &ours), &engine, &idle)?;
    Ok(engine.joined(&found.catalog))
}

/// A module that registers `class`, with a warning a game may well have.
fn module(class: &str, value: &str) -> String {
    [
        "use godot::prelude::*;\n\n#[derive(GodotClass)]\n#[class(init, base=Node)]\nstruct ",
        class,
        " {\n    base: Base<Node>,\n}\n\npub fn value() -> u32 {\n    let unused = 0;\n    ",
        value,
        "\n}\n",
    ]
    .concat()
}

/// What the route refuses, reports and builds again, on a project of its own.
fn route(generated: &Generated) -> Outcome {
    let project = repository().join("target/combined-modules");
    launch::clear(&project)?;
    let folder = project.join(MODULES);
    fs::create_dir_all(&folder)?;
    let extra = folder.join("extra.rs");
    let store = Store::open(&repository().join("target/game-store-debug"))?.with_project(&project);
    let build = || store.build(generated, Profile::Debug, &AtomicBool::new(false));

    for (class, whose) in [
        ("Duel", "a class of the documents"),
        ("Node3D", "a class of the engine"),
        ("AbilitySystemComponent", "a class of a core"),
    ] {
        fs::write(&extra, module(class, "1"))?;
        let Err(StoreError::Modules(said)) = build() else {
            return Err([class, " was not refused"].concat().into());
        };
        let expected = [
            "rust_modules/extra.rs:5: the class name ",
            class,
            " is already ",
            whose,
        ];
        assert_eq!(said, expected.concat());
    }

    let broken = "//! Broken.\n\npub fn wrong() -> u32 {\n    \"text\"\n}\n";
    fs::write(&extra, broken)?;
    let Err(StoreError::Failed { report, .. }) = build() else {
        return Err("a broken module built".into());
    };
    let located = report.diagnostics.iter().any(|found| {
        let file = found.file.as_deref().map(|file| file.replace('\\', "/"));
        file.is_some_and(|file| file.ends_with("combined-modules/rust_modules/extra.rs"))
            && found.place.is_some_and(|place| place.line == 4)
    });
    assert!(located, "{:?}", report.diagnostics);

    fs::write(&extra, module("Extra", "1"))?;
    let first = build()?;
    let again = build()?;
    assert!(again.reused, "an unchanged module was built again");
    assert_eq!(again.generation.identity(), first.generation.identity());
    fs::write(&extra, module("Extra", "2"))?;
    let edited = build()?;
    assert_ne!(edited.generation.identity(), first.generation.identity());
    assert_eq!(fs::read_dir(&folder)?.count(), 1, "the folder was written");
    Ok(())
}

/// The sources say what the run cannot: one place registers the library, and
/// the content that makes the one world holds the trees and the queries.
fn inspect(generated: &Generated) -> Outcome {
    let text = |path: &str| {
        let file = generated.files.iter().find(|file| file.path == path);
        file.map(|file| file.text.as_str())
            .ok_or_else(|| [path, " was not written"].concat())
    };
    let registrations: usize = generated
        .files
        .iter()
        .map(|file| file.text.matches("#[gdextension]").count())
        .sum();
    assert_eq!(registrations, 1, "the library must register in one place");
    let content = text("src/content.rs")?;
    for part in ["pub fn install()", "states_godot::install(TREES, QUERIES)"] {
        assert!(content.contains(part), "the content lacks {part}");
    }
    assert_eq!(content.matches("World::new(").count(), 1, "one world");
    assert!(text("src/classes.rs")?.contains("Duel"), "no graph class");
    assert!(!generated.cores.is_empty(), "the cores were not linked");
    Ok(())
}

/// Every library in the exported folder.
fn libraries(folder: &Path, found: &mut Vec<PathBuf>) -> Outcome {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            libraries(&path, found)?;
        } else if path.extension().is_some_and(|held| held == "dll") {
            found.push(path);
        }
    }
    Ok(())
}

/// What the exported game must have said, and nothing that went wrong.
fn judge(log: &str) -> Outcome {
    let lines: Vec<&str> = log.lines().map(str::trim_end).collect();
    for receipt in RECEIPTS {
        let line = ["ok ", receipt].concat();
        assert!(lines.contains(&line.as_str()), "missing {line}: {log}");
    }
    let wrong = lines.iter().any(|line| {
        ["FAIL ", "ERROR:", "SCRIPT ERROR"]
            .iter()
            .any(|start| line.starts_with(start))
    });
    assert!(!wrong, "{log}");
    Ok(())
}

#[test]
fn an_exported_game_joins_handwritten_rust_and_compiled_graphs() -> Outcome {
    let templates = pack::templates()?;
    let presets = pack::presets(&templates)?;
    let sample = project::sample()?;
    let ours = [String::from("Duel")];
    let offered = project::catalog(&sample, NAME, &ours)?;
    let first = compiled(&offered)?;
    let synced = synced(&first)?;
    let heard = synced.member("Hand", "heard", |_| true);
    assert!(heard.is_some(), "the handwritten class is not offered");
    route(&first)?;
    let generated = compiled(&synced)?;
    inspect(&generated)?;
    // One run is kept: its logs are the evidence, the earlier ones only take room.
    let root = repository().join("target/combined-export");
    launch::clear(&root)?;
    for (profile, name, export) in [
        (Profile::Debug, "debug", "--export-debug"),
        (Profile::Release, "release", "--export-release"),
    ] {
        let store = Store::open(&repository().join(["target/game-store-", name].concat()))?;
        let store = store.with_project(&home());
        let built = store.build(&generated, profile, &AtomicBool::new(false))?;
        store.activate(&built.generation)?;
        let project = root.join(name).join("project");
        let out = root.join(name).join("out");
        fs::create_dir_all(&project)?;
        fs::create_dir_all(&out)?;
        install(&built.generation, &project)?;
        fs::write(project.join("project.godot"), PROJECT)?;
        fs::write(project.join("main.tscn"), SCENE)?;
        fs::write(project.join("export_presets.cfg"), &presets)?;

        let engine = |arguments: &[&str]| {
            let mut command = Command::new(pack::godot()?);
            command.arg("--headless").arg("--path").arg(&project);
            command.args(arguments).current_dir(&project);
            Made::Ok(command)
        };
        let limit = Duration::from_secs(180);
        pack::run(&mut engine(&["--import"])?, &out.join("import.log"), limit)?;
        let game = out.join("game.exe");
        let mut exporting = engine(&[export, "Windows Desktop"])?;
        pack::run(exporting.arg(&game), &out.join("export.log"), limit)?;
        assert!(game.is_file(), "no game was exported");
        let mut found = Vec::new();
        libraries(&out, &mut found)?;
        let made = fs::read(built.generation.library())?;
        let shipped: Vec<Vec<u8>> = found.iter().map(fs::read).collect::<Result<_, _>>()?;
        assert!(
            shipped == [made],
            "the export must hold the game's one library"
        );

        // The game has nothing of the project or the store to lean on.
        let away = root.join(name).join("project-away");
        fs::rename(&project, &away)?;
        let log = out.join("run.log");
        let mut playing = Command::new(&game);
        playing.arg("--headless").arg("--log-file").arg(&log);
        playing.args(["--fixed-fps", "60", "--quit-after", "600"]);
        playing.current_dir(&out);
        pack::run(
            &mut playing,
            &out.join("console.log"),
            Duration::from_secs(60),
        )?;
        fs::rename(&away, &project)?;
        judge(&fs::read_to_string(&log)?.replace("\r\n", "\n"))?;
    }
    Ok(())
}
