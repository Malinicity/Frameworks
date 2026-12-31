//! Audit 8.14: every `#[func]` of the gas and role playing adapters, called by
//! a graph. The calls are made from the catalog the editor uses, compiled and
//! run in the engine. What each one did is written under `target/graph-members`.

#[path = "graph_members/author.rs"]
mod author;
#[path = "engine/launch.rs"]
mod launch;
#[path = "graph_members/project.rs"]
mod project;
#[path = "../../compiler/tests/cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;

use author::Author;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use support::Outcome;
use visual::catalog::{Availability, Catalog, Form, Owner};

/// The declarations to answer for, one `func` row each.
const MATRIX: &str = include_str!("data/coverage-matrix.tsv");
const NAME: &str = "graph-members";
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
[node name=\"Tree\" type=\"StateTreeRunner\" parent=\".\"]\n\n\
[node name=\"Asker\" type=\"QueryRunner\" parent=\".\"]\n\n\
[node name=\"Overlay\" type=\"GasOverlay\" parent=\".\"]\n\n\
[node name=\"Flat\" type=\"TargetReticle2D\" parent=\".\"]\n\n\
[node name=\"Deep\" type=\"TargetReticle3D\" parent=\".\"]\n\n\
[node name=\"Cue\" type=\"CueNotify\" parent=\".\"]\n\
auto_destroy = false\n";

/// Adapter classes the matrix has no row for: every method of theirs is
/// called like the others.
const ALSO: [&str; 3] = ["GasSpec", "QueryRunner", "StateTreeRunner"];

/// A declared function: its class and its name.
type Declared = (String, String);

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
    let listed = rows.iter().map(|(class, _)| class.as_str());
    let classes: BTreeSet<&str> = listed.chain(ALSO).collect();
    let mut found = Vec::new();
    for class in classes {
        let Some(owner) = catalog.owner(class) else {
            continue;
        };
        for entry in &owner.members {
            let row = (String::from(class), String::from(&*entry.name));
            let method = matches!(entry.form, Form::Method { .. });
            if method && !rows.contains(&row) && !is_accessor(owner, &entry.name) {
                found.push(row);
            }
        }
    }
    found
}

/// The project with the graph built beside the sample's library.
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
    let library = project::sample()?;
    let ours = [String::from("Probe")];
    let catalog = project::catalog(&library, NAME, &ours)?;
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
    let scenes = [("main.tscn", SCENE)];
    let fixture = &author.fixture;
    let project = project::assemble(fixture, &catalog, &library, NAME, &scenes)?;
    let run = project::Running::start(&project, "engine.log", &["--quit-after", "10"])?;
    let said = run.finished()?;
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
    let out = project::repository().join("target/graph-members");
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
    let faults: Vec<&str> = said
        .lines()
        .filter(|line| line.contains("Frameworks fault"))
        .collect();
    assert!(faults.is_empty(), "{faults:?}");
    Ok(())
}
