//! Audit 8.14: every `#[func]` of the gas and role playing adapters, called by
//! a graph. The calls are made from the catalog the editor uses, compiled and
//! run in the engine. What each one did is written under `target/graph-members`.

#[path = "graph_members/author.rs"]
mod author;
#[path = "engine/launch.rs"]
mod launch;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;

use author::Author;
use builder::{Profile, Store, install};
use compiler::{Input, compile};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use support::{Made, Outcome};
use visual::catalog::{Availability, Catalog, Form, Owner};

/// The declarations to answer for, one `func` row each.
const MATRIX: &str = include_str!("../../../artifacts/retest/gas-visual/coverage-matrix.tsv");
const EXTENSION: &str =
    include_str!("../../../examples/action_sample/project/action_sample.gdextension");
const SETTINGS: &str = "config_version=5\n\n[application]\nconfig/name=\"graph_members\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n\
[node name=\"Probe\" type=\"Probe\"]\n\n\
[node name=\"Hero\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Hero\"]\n\
attribute_sets = Array[String]([\"combatant\"])\n\n\
[node name=\"Bag\" type=\"ItemBag\" parent=\"Hero\"]\n\n\
[node name=\"Journal\" type=\"QuestJournal\" parent=\"Hero\"]\n\
bag = NodePath(\"../Bag\")\n\n\
[node name=\"Foe\" type=\"Node\" parent=\".\"]\n\n\
[node name=\"AbilitySystemComponent\" type=\"AbilitySystemComponent\" parent=\"Foe\"]\n\
attribute_sets = Array[String]([\"combatant\"])\n\n\
[node name=\"Chest\" type=\"ItemBag\" parent=\"Foe\"]\n\n\
[node name=\"Talk\" type=\"DialogueRunner\" parent=\".\"]\n\n\
[node name=\"Overlay\" type=\"GasOverlay\" parent=\".\"]\n\n\
[node name=\"Flat\" type=\"TargetReticle2D\" parent=\".\"]\n\n\
[node name=\"Deep\" type=\"TargetReticle3D\" parent=\".\"]\n\n\
[node name=\"Cue\" type=\"CueNotify\" parent=\".\"]\n\
auto_destroy = false\n";

/// A declared function: its class and its name.
type Declared = (String, String);

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn declared() -> Vec<Declared> {
    let rows = MATRIX.lines().filter_map(|line| {
        let mut held = line.split('\t');
        let (kind, class, signature) = (held.next()?, held.next()?, held.next()?);
        let name = signature.split('(').next()?;
        kind.starts_with("func")
            .then(|| (String::from(class), String::from(name)))
    });
    rows.collect()
}

/// The sample's library, which holds both adapters.
fn sample() -> Made<PathBuf> {
    let status = Command::new(env!("CARGO"))
        .args(["build", "--locked", "-p", "action_sample"])
        .current_dir(repository())
        .status()?;
    if !status.success() {
        return Err("the sample library did not build".into());
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| repository().join("target"), PathBuf::from);
    Ok(target.join("debug/action_sample.dll"))
}

fn place_sample(project: &Path, library: &Path) -> Outcome {
    fs::create_dir_all(project.join("bin"))?;
    fs::write(project.join("project.godot"), SETTINGS)?;
    fs::write(project.join("action_sample.gdextension"), EXTENSION)?;
    fs::copy(library, project.join("bin/action_sample_debug.dll"))?;
    Ok(())
}

/// What the engine offers with the classes of the sample's library, asked as
/// the editor's Sync Project Catalog asks.
fn catalog(library: &Path) -> Made<Catalog> {
    let store = repository().join("target/game-catalog-graph-members");
    let idle = AtomicBool::new(false);
    let engine = match builder::stored(&store, None, &idle).filter(|held| held.current) {
        Some(held) => held.catalog,
        None => builder::refresh(&store, None, &idle)?,
    };
    let project = repository().join("target/game-project-graph-members-catalog");
    launch::clear(&project)?;
    place_sample(&project, library)?;
    let ours = [String::from("Probe")];
    let found = builder::refresh_classes(&store, None, (&project, &ours), &engine, &idle)?;
    Ok(engine.joined(&found.catalog))
}

/// Why the catalog does not give `name` to a graph, if it does not.
fn withheld(catalog: &Catalog, (class, name): &Declared) -> Option<String> {
    let method = |form: &Form| matches!(form, Form::Method { .. });
    let Some((owner, entry)) = catalog.member(class, name, method) else {
        return Some("the catalog does not list it".into());
    };
    if let Availability::Unavailable(reason) = entry.availability {
        return Some(reason.message().into());
    }
    let offer = catalog.offer(owner, entry);
    offer
        .is_none()
        .then(|| "its signature names a type that a document cannot take".into())
}

/// Whether `name` reads or writes a property of `owner`: the binding makes
/// those for `#[var]`, and no one declares them as a function.
fn is_accessor(owner: &Owner, name: &str) -> bool {
    let of = name
        .strip_prefix("get_")
        .or_else(|| name.strip_prefix("set_"));
    of.is_some_and(|property| {
        let mut held = owner.named(property);
        held.any(|entry| matches!(entry.form, Form::Property { .. }))
    })
}

/// The methods of the classes of the matrix that it has no row for.
fn unlisted(catalog: &Catalog, rows: &[Declared]) -> Vec<Declared> {
    let classes: BTreeSet<&String> = rows.iter().map(|(class, _)| class).collect();
    let mut found = Vec::new();
    for class in classes {
        let Some(owner) = catalog.owner(class) else {
            continue;
        };
        for entry in &owner.members {
            let row = (class.clone(), String::from(&*entry.name));
            let method = matches!(entry.form, Form::Method { .. });
            if method && !rows.contains(&row) && !is_accessor(owner, &entry.name) {
                found.push(row);
            }
        }
    }
    found
}

/// The project with the graph built beside the sample's library.
fn project(author: &Author<'_>, catalog: &Catalog, library: &Path) -> Made<PathBuf> {
    let input = Input::capture(&author.fixture.authoring, |_| None)?;
    let input = input.agreeing(catalog, true)?;
    let generated = compile(&input)?;
    let store = Store::open(&repository().join("target/game-store-debug"))?;
    let built = store.build(&generated, Profile::Debug, &AtomicBool::new(false))?;
    let project = repository().join("target/game-project-graph-members");
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    place_sample(&project, library)?;
    fs::write(project.join("main.tscn"), SCENE)?;
    let cache = project.join(".godot");
    fs::create_dir_all(&cache)?;
    let list = cache.join("extension_list.cfg");
    let mut listed = match fs::read_to_string(&list) {
        Ok(text) => text.trim_end().to_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    listed.push_str("\nres://action_sample.gdextension\n");
    fs::write(list, listed.trim_start())?;
    Ok(project)
}

/// Run the project to its end and return what was printed, errors included:
/// an adapter may refuse a call aloud.
fn run(project: &Path) -> Made<String> {
    let log = project.join("engine.log");
    let sink = fs::File::create(&log)?;
    let mut child = Command::new(launch::godot()?)
        .args(["--headless", "--quit-after", "10", "--path"])
        .arg(project)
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
    if !status.success() {
        return Err(said.into());
    }
    Ok(said)
}

/// The calls that returned, and what the engine complained of during each.
fn returned(said: &str) -> BTreeMap<String, Option<String>> {
    let mut open: Vec<(&str, Option<String>)> = Vec::new();
    let mut done = BTreeMap::new();
    for line in said.lines() {
        if let Some(call) = line.strip_prefix("CALLING ") {
            open.push((call, None));
        } else if let Some(call) = line.strip_prefix("RETURNED ") {
            if let Some((held, complaint)) = open.pop()
                && held == call
            {
                done.insert(String::from(call), complaint);
            }
        } else if (line.starts_with("ERROR:") || line.starts_with("SCRIPT ERROR:"))
            && let Some((_, complaint)) = open.last_mut()
        {
            complaint.get_or_insert_with(|| String::from(line));
        }
    }
    done
}

/// The matrix with its `graph` column filled from this run.
fn filled(states: &BTreeMap<String, String>, heard: bool) -> String {
    let mut out = String::new();
    for line in MATRIX.lines() {
        let mut held: Vec<String> = line.split('\t').map(String::from).collect();
        let key = match (held.first(), held.get(1), held.get(2)) {
            (Some(kind), Some(class), Some(signature)) => {
                let name = signature.split('(').next().map_or("", |name| name);
                let call = [class.as_str(), ".", name].concat();
                if kind.starts_with("func") {
                    states.get(&call).cloned()
                } else if heard && call == "AbilitySystemComponent.ability_granted" {
                    Some(String::from("ejecutado"))
                } else {
                    None
                }
            }
            _ => None,
        };
        if let (Some(state), Some(column)) = (key, held.get_mut(6)) {
            *column = state;
        }
        out.push_str(&held.join("\t"));
        out.push('\n');
    }
    out
}

#[test]
fn every_declared_function_is_called_from_a_graph_or_says_why_not() -> Outcome {
    let library = sample()?;
    let catalog = catalog(&library)?;
    let mut rows = declared();
    let extra = unlisted(&catalog, &rows);
    rows.extend(extra.iter().cloned());

    let mut refused: BTreeMap<String, String> = BTreeMap::new();
    let mut offered: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for row in &rows {
        let (class, name) = row;
        match withheld(&catalog, row) {
            Some(reason) => {
                refused.insert([class.as_str(), ".", name].concat(), reason);
            }
            None => offered.entry(class).or_default().push(name),
        }
    }
    let author = Author::written(&catalog, &offered)?;
    let said = run(&project(&author, &catalog, &library)?)?;
    let done = returned(&said);

    let mut states: BTreeMap<String, String> = BTreeMap::new();
    let mut report = String::new();
    let mut failed = Vec::new();
    for (class, name) in &rows {
        let call = [class.as_str(), ".", name].concat();
        let (state, note) = match (refused.get(&call), done.get(&call)) {
            (Some(reason), _) => ("no invocable", reason.clone()),
            (None, Some(complaint)) => {
                let complaint = complaint.as_deref().map_or("", |said| said);
                ("ejecutado", String::from(complaint))
            }
            (None, None) => {
                failed.push(call.clone());
                (
                    "fallo",
                    String::from("offered, and the call did not return"),
                )
            }
        };
        report.push_str(&[call.as_str(), "\t", state, "\t", &note, "\n"].concat());
        states.insert(call, state.into());
    }
    let out = repository().join("target/graph-members");
    fs::create_dir_all(&out)?;
    let totals = [
        "declared ",
        &rows.len().to_string(),
        ", offered ",
        &(rows.len() - refused.len()).to_string(),
        ", returned ",
        &done.len().to_string(),
        ", not callable ",
        &refused.len().to_string(),
        ", without a row ",
        &extra.len().to_string(),
        "\n",
    ]
    .concat();
    fs::write(out.join("report.tsv"), [totals.as_str(), &report].concat())?;
    let heard = said.lines().any(|line| line == "HEARD ability_granted");
    fs::write(out.join("coverage-matrix.tsv"), filled(&states, heard))?;
    fs::write(out.join("engine.log"), &said)?;
    assert!(failed.is_empty(), "{totals}{failed:?}\n{said}");
    Ok(())
}
