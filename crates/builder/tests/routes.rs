//! The audit findings 8.10 to 8.12 walked by a graph: a copy of the editor's `GrantDemo`
//! fixture over the sample's gas and role playing library, run in the engine and exported.

#[path = "engine/launch.rs"]
mod launch;
mod support {
    pub type Made<T> = Result<T, Box<dyn std::error::Error>>;
    pub type Outcome = Made<()>;
}

use builder::{Profile, Store, install};
use compiler::{Input, compile};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use support::{Made, Outcome};
use visual::authoring::Authoring;
use visual::catalog::{Catalog, Form};
use visual::semantic::{Purity, Route, Shape};

const DOCUMENT: &str = include_str!("../../../artifacts/retest/gas-visual/GrantDemo-routes.fwdoc");
const EXTENSION: &str =
    include_str!("../../../examples/action_sample/project/action_sample.gdextension");
const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"routes\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Demo\" type=\"GrantDemo\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
attribute_sets = Array[String]([\"combatant\"])\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n\
[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\n\
bag = NodePath(\"../Bag\")\n\n\
[node name=\"Foe\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Foe\"]\n\
attribute_sets = Array[String]([\"combatant\"])\n\n\
[node name=\"Chest\" type=\"ItemBag\" parent=\"Foe\"]\n";

/// What the graph prints, in order. A handler prints inside the call that raised its signal.
const SAID: &[&str] = &[
    // Two grants of one ability, told apart; an input bound to the first.
    "1",
    "2",
    "true",
    // The second on another actor: its handler reads it and confirms from inside the signal.
    "2",
    "CONFIRMED",
    "true",
    // The first on its own actor.
    "1",
    "CONFIRMED",
    "true",
    "CONFIRMED",
    "CANCELLED",
    // Another actor cannot remove the second; its own removes only that one.
    "false",
    "true",
    "1",
    // The first still activates; the handle of the second is stale.
    "1",
    "CONFIRMED",
    "true",
    "false",
    // The bag is asked while it tells of a change, and the quest followed it.
    "3",
    "3",
    // A transfer: asked while it happens, both sides left as they must be.
    "0",
    "true",
    "0",
    "0",
    // A transfer to itself changes nothing and tells nothing.
    "2",
    "false",
    "2",
    "2",
    "GRANT_DEMO_DONE",
];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The sample's library of `profile`, built from its sources.
fn sample(release: bool) -> Made<PathBuf> {
    let mut command = Command::new(env!("CARGO"));
    command.args(["build", "--locked", "-p", "action_sample"]);
    if release {
        command.arg("--release");
    }
    let built = command.current_dir(repository()).status()?;
    if !built.success() {
        return Err("the sample library did not build".into());
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| repository().join("target"), PathBuf::from);
    let profile = if release { "release" } else { "debug" };
    Ok(target.join(profile).join("libaction_sample.so"))
}

fn authoring() -> Made<Authoring> {
    let data = visual::document::decode(DOCUMENT).map_err(|error| error.problem.message())?;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

/// What the engine offers with the classes the sample's library adds to it, asked as the
/// editor's Sync Project Catalog asks.
fn catalog() -> Made<Catalog> {
    let store = repository().join("target/game-catalog-routes");
    let idle = AtomicBool::new(false);
    let engine = match builder::stored(&store, None, &idle).filter(|held| held.current) {
        Some(held) => held.catalog,
        None => builder::refresh(&store, None, &idle)?,
    };
    let project = repository().join("target/game-project-routes-catalog");
    launch::clear(&project)?;
    fs::create_dir_all(project.join("bin"))?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("action_sample.gdextension"), EXTENSION)?;
    fs::copy(
        sample(false)?,
        project.join("bin/libaction_sample_debug.so"),
    )?;
    let ours = [String::from("GrantDemo")];
    let found = builder::refresh_classes(&store, None, (&project, &ours), &engine, &idle)?;
    Ok(engine.joined(&found.catalog))
}

/// A project with the document built for `profile` beside the sample's library.
fn project(profile: Profile, name: &str) -> Made<PathBuf> {
    let authoring = authoring()?;
    let generated = compile(&Input::capture(&authoring, |_| None)?)?;
    let root = match profile {
        Profile::Debug => "target/game-store-debug",
        Profile::Release => "target/game-store-release",
    };
    let store = Store::open(&repository().join(root))?;
    let built = store.build(&generated, profile, &AtomicBool::new(false))?;
    let project = repository().join(["target/game-project-", name].concat());
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    fs::write(project.join("action_sample.gdextension"), EXTENSION)?;
    fs::create_dir_all(project.join("bin"))?;
    let release = matches!(profile, Profile::Release);
    fs::copy(
        sample(false)?,
        project.join("bin/libaction_sample_debug.so"),
    )?;
    if release {
        fs::copy(
            sample(true)?,
            project.join("bin/libaction_sample_release.so"),
        )?;
    }
    let list = project.join(".godot/extension_list.cfg");
    fs::create_dir_all(project.join(".godot"))?;
    let mut listed = match fs::read_to_string(&list) {
        Ok(text) => text.trim_end().to_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    listed.push_str("\nres://action_sample.gdextension\n");
    fs::write(list, listed.trim_start())?;
    Ok(project)
}

/// Runs `program` to its end and returns what it printed, refusing an engine error.
fn engine(program: &Path, folder: &Path, args: &[&str]) -> Made<String> {
    let log = folder.join("engine.log");
    let sink = fs::File::create(&log)?;
    let mut child = Command::new(program)
        .args(args)
        .current_dir(folder)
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
    let said = fs::read_to_string(&log)?.replace("\r\n", "\n");
    if !status.success() || said.lines().any(|line| line.starts_with("ERROR:")) {
        return Err(said.into());
    }
    Ok(said)
}

/// The lines the graph printed: what the engine says of itself is left out.
fn printed(said: &str) -> Vec<&str> {
    said.lines()
        .filter(|line| {
            !line.is_empty()
                && !line.starts_with(' ')
                && !line.starts_with("Godot Engine")
                && !line.starts_with("Initialize godot-rust")
                && !line.starts_with("WARNING:")
        })
        .collect()
}

/// The preset that exports `folder` with the release template the workspace holds.
fn preset(folder: &Path) -> Outcome {
    let templates = std::env::var_os("FRAMEWORKS_AOT_TEMPLATES")
        .map_or_else(|| repository().join("target/templates"), PathBuf::from);
    let template = std::path::absolute(templates)?.join("linux_release.x86_64");
    if !template.is_file() {
        return Err(
            "no release template under target/templates or FRAMEWORKS_AOT_TEMPLATES".into(),
        );
    }
    let template = template.to_string_lossy();
    let text = [
        "[preset.0]\nname=\"Linux\"\nplatform=\"Linux\"\nrunnable=true\n",
        "export_filter=\"all_resources\"\ninclude_filter=\"\"\nexclude_filter=\"\"\n",
        "[preset.0.options]\nbinary_format/architecture=\"x86_64\"\nbinary_format/embed_pck=false\n",
        "debug/export_console_wrapper=0\n",
        "custom_template/release=\"",
        &template,
        "\"\n",
    ]
    .concat();
    fs::write(folder.join("export_presets.cfg"), text)?;
    Ok(())
}

#[test]
fn the_exported_release_says_what_the_run_says() -> Outcome {
    let project = project(Profile::Release, "routes-export")?;
    preset(&project)?;
    let godot = launch::godot()?;
    engine(&godot, &project, &["--headless", "--path", ".", "--import"])?;
    let out = std::path::absolute(repository())?.join("target/game-export-routes");
    launch::clear(&out)?;
    fs::create_dir_all(&out)?;
    let game = out.join("routes.x86_64");
    let to = game.to_string_lossy();
    let exporting = [
        "--headless",
        "--path",
        ".",
        "--export-release",
        "Linux",
        &to,
    ];
    engine(&godot, &project, &exporting)?;
    let said = engine(&game, &out, &["--headless", "--quit-after", "3"])?;
    assert_eq!(printed(&said), SAID, "in:\n{said}");
    Ok(())
}

#[test]
fn the_graph_walks_the_audit_routes_run_from_the_project() -> Outcome {
    let project = project(Profile::Debug, "routes-run")?;
    let said = engine(
        &launch::godot()?,
        &project,
        &["--headless", "--path", ".", "--quit-after", "3"],
    )?;
    assert_eq!(printed(&said), SAID, "in:\n{said}");
    Ok(())
}

/// The functions declared pure when `catalog` offers them as impure, or the other way.
fn purity_drift(authoring: &Authoring, catalog: &Catalog) -> Made<Vec<String>> {
    let mut drifted = Vec::new();
    for native in &authoring.symbols().natives {
        let taken = native.members.iter();
        for member in taken.filter(|held| held.route != Route::Stated) {
            let Shape::Function {
                purity, outputs, ..
            } = &member.shape
            else {
                continue;
            };
            let name = [&*native.name, ".", &member.name].concat();
            let owner = catalog.owner(&native.name).ok_or_else(|| name.clone())?;
            let reads = owner
                .named(&member.name)
                .find_map(|entry| match &entry.form {
                    Form::Method { reads, .. } => Some(*reads),
                    _ => None,
                });
            let pure = reads.ok_or_else(|| name.clone())? && !outputs.is_empty();
            if (*purity == Purity::Pure) != pure {
                drifted.push(name);
            }
        }
    }
    Ok(drifted)
}

/// A declaration the engine states otherwise is one the editor flags and a build refuses.
#[test]
fn the_document_declares_the_members_the_engine_has() -> Outcome {
    let catalog = catalog()?;
    let authoring = authoring()?;
    let classes = authoring.restated(&catalog);
    assert!(classes.is_empty(), "classes to sync: {classes:?}");
    let members = authoring.drifted(&catalog);
    assert!(members.is_empty(), "members to sync: {members:?}");
    Input::capture(&authoring, |_| None)?.agreeing(&catalog, true)?;
    // Neither of those compares what a revision does not cover, such as purity.
    let pure = purity_drift(&authoring, &catalog)?;
    assert!(pure.is_empty(), "purity differs from the catalog: {pure:?}");
    Ok(())
}
