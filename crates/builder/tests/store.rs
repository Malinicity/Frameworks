//! Generations survive failure, interruption and cancellation, and only an
//! admitted activation says which one is active.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "engine/fixtures.rs"]
mod fixtures;
#[path = "engine/launch.rs"]
mod launch;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use engine::{generated, repository};
use launch::{clear, godot};

use builder::{CommitGate, Failure, Generation, Level, Profile, Store, StoreError, install};
use compiler::{Generated, Origin};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};
use support::{Made, Outcome};

/// The tests that share a store take turns.
static SHARED: Mutex<()> = Mutex::new(());

/// The same for the store that tests empty before they use it.
static EMPTIED: Mutex<()> = Mutex::new(());

fn emptied() -> Made<(MutexGuard<'static, ()>, PathBuf)> {
    let turn = EMPTIED.lock().map_err(|_| "the store lock was poisoned")?;
    let root = repository().join("target/game-store-two");
    clear(&root)?;
    Ok((turn, root))
}

/// The same program with one call into the support code misspelled, so rustc
/// rejects exactly one place that a node produced.
fn broken(good: &Generated) -> Made<Generated> {
    let mut bad = good.clone();
    let file = bad
        .files
        .iter_mut()
        .find(|item| item.path.ends_with("functions.rs"))
        .ok_or("no functions file")?;
    let at = file
        .text
        .find("support::add(")
        .ok_or("no checked addition")?;
    file.text.replace_range(at..at + 13, "support::adx(");
    Ok(bad)
}

/// The line of the facade that hands the result of a call to the engine.
const RESULT: &str = "Ok(value) });";

/// The corpus with another result for `ADD`: a second, different library.
fn other(good: &Generated) -> Made<Generated> {
    let mut changed = good.clone();
    let file = changed
        .files
        .iter_mut()
        .find(|item| item.path.ends_with("facade.rs"))
        .ok_or("no facade file")?;
    let at = file.text.find("fn add(").ok_or("no add function")?;
    let ok = file
        .text
        .get(at..)
        .and_then(|rest| rest.find(RESULT))
        .ok_or("no result arm")?;
    file.text
        .replace_range(at + ok..at + ok + RESULT.len(), "Ok(value + 1000) });");
    Ok(changed)
}

fn build(store: &Store, program: &Generated) -> Result<builder::Built, StoreError> {
    store.build(program, Profile::Debug, &AtomicBool::new(false))
}

/// The emptied store at `root`, holding two verified generations: A, then B.
fn two(root: &Path) -> Made<(Store, Generation, Generation)> {
    let store = Store::open(root)?;
    let good = generated()?;
    let first = build(&store, &good)?.generation;
    let second = build(&store, &other(&good)?)?.generation;
    assert_ne!(first.number(), second.number());
    assert_eq!(store.active()?, None, "a build activated itself");
    Ok((store, first, second))
}

#[test]
fn a_failed_build_keeps_the_last_good_generation_and_points_at_the_node() -> Outcome {
    let _turn = SHARED.lock().map_err(|_| "the store lock was poisoned")?;
    let good = generated()?;
    let root = repository().join("target/game-store-debug");
    let store = Store::open(&root)?;
    let built = build(&store, &good)?;
    store.activate(&built.generation)?;

    let bad = broken(&good)?;
    let outcome = build(&store, &bad);
    let Err(StoreError::Failed { report, .. }) = outcome else {
        assert!(outcome.is_err(), "the broken source built");
        return Err("the broken source failed for another reason than rustc".into());
    };
    assert!(!report.success);
    let error = report
        .diagnostics
        .iter()
        .find(|item| item.level == Level::Error && item.place.is_some())
        .ok_or("rustc reported no error with a place")?;
    let (file, place) = (
        error.file.as_deref().ok_or("no file")?,
        error.place.ok_or("no place")?,
    );
    let origin = bad
        .origin_at(file, place.start)
        .ok_or("the error maps to no node")?;
    assert!(matches!(origin, Origin::Node { .. }), "{origin:?}");
    assert_eq!(
        store.active()?,
        Some(built.generation.clone()),
        "the failed build moved the active generation"
    );

    let again = build(&store, &good)?;
    assert!(again.reused, "an identical source is not built twice");
    assert_eq!(again.generation, built.generation);
    // A reused generation is loaded again but never compiled again, and the
    // time each part took is told as it happened.
    assert!(again.spent.cargo.is_none(), "{:?}", again.spent);
    assert!(again.spent.proof.is_some(), "{:?}", again.spent);
    assert!(built.spent.proof.is_some(), "{:?}", built.spent);
    assert!(again.spent.prepare > std::time::Duration::ZERO);
    // A machine that cannot build says so and leaves what was active.
    let lacking = Store::open(&root)?.with_engine(root.join("no-engine.exe"));
    let refused = build(&lacking, &good);
    assert!(
        matches!(refused, Err(StoreError::Environment(_))),
        "{refused:?}"
    );
    assert_eq!(store.active()?, Some(built.generation));
    Ok(())
}

#[test]
fn only_an_admitted_activation_moves_the_active_generation() -> Outcome {
    let (_turn, root) = emptied()?;
    let (store, first, second) = two(&root)?;
    store.activate(&first)?;

    // A request canceled before its commit changes nothing.
    let canceled = AtomicBool::new(true);
    let outcome = store.activate_checked(&second, &canceled, &CommitGate::default());
    assert!(matches!(
        outcome,
        Err(StoreError::Cargo(Failure::Cancelled))
    ));
    let gate = CommitGate::default();
    assert!(gate.cancel());
    let outcome = store.activate_checked(&second, &AtomicBool::new(false), &gate);
    assert!(matches!(
        outcome,
        Err(StoreError::Cargo(Failure::Cancelled))
    ));
    assert_eq!(store.active()?, Some(first.clone()));

    // A commit that happened cannot be canceled afterwards.
    let gate = CommitGate::default();
    store.activate_checked(&second, &AtomicBool::new(false), &gate)?;
    assert!(!gate.cancel());
    assert_eq!(store.active()?, Some(second.clone()));

    // An earlier generation may be activated again; it is the newest receipt.
    store.activate(&first)?;
    assert_eq!(Store::open(&root)?.active()?, Some(first));
    Ok(())
}

#[test]
fn a_lost_or_damaged_receipt_falls_back_only_to_an_admitted_generation() -> Outcome {
    let (_turn, root) = emptied()?;
    let (store, first, second) = two(&root)?;
    store.activate(&first)?;
    store.activate(&second)?;
    let third = root.join("generations/9999");
    fs::create_dir_all(&third)?;

    // The newest receipt is gone: the one before it, never another number.
    let receipts = [root.join("active.0"), root.join("active.1")];
    let newest = receipts
        .iter()
        .find(|path| fs::read_to_string(path).is_ok_and(|text| text.starts_with("active-v1 2 ")))
        .ok_or("no second receipt")?;
    let held = fs::read(newest)?;
    for bytes in [vec![0xff], vec![b'x'; 4097], b"active-v1 2 half".to_vec()] {
        fs::write(newest, bytes)?;
        let fallback = store.recover_active()?;
        assert_eq!(fallback.generation, Some(first.clone()));
        assert!(fallback.warning.is_some());
        store.activate(&second)?;
        assert_eq!(store.active()?, Some(second.clone()));
    }
    fs::write(newest, "active-v1 2 half")?;
    assert_eq!(store.active()?, Some(first.clone()));
    fs::remove_file(newest)?;
    assert_eq!(store.active()?, Some(first.clone()));
    fs::write(newest, held)?;
    assert_eq!(store.active()?, Some(second.clone()));

    // The activated library was edited without changing its size.
    let mut bytes = fs::read(second.library())?;
    let middle = bytes.len() / 2;
    let byte = bytes.get_mut(middle).ok_or("empty library")?;
    *byte ^= 0xff;
    fs::write(second.library(), bytes)?;
    let recovery = store.recover_active()?;
    assert_eq!(recovery.generation, Some(first.clone()));
    assert!(recovery.warning.is_some(), "the damage was not reported");

    // With both damaged there is a diagnostic and no generation.
    let manifest = first.library().with_file_name("manifest");
    let text = fs::read_to_string(&manifest)?;
    let cut = text.find("\nidentity").ok_or("no identity line")?;
    fs::write(&manifest, text.get(..=cut).ok_or("no header")?)?;
    let recovery = store.recover_active()?;
    assert_eq!(recovery.generation, None);
    assert!(recovery.warning.is_some());
    Ok(())
}

#[test]
fn a_generation_that_gained_a_file_or_belongs_elsewhere_is_not_activated() -> Outcome {
    let (_turn, root) = emptied()?;
    let (store, first, second) = two(&root)?;
    let extra = first.library().with_extension("exp");
    fs::write(&extra, "same stem")?;
    assert!(first.verify().is_err());
    assert!(store.activate(&first).is_err());
    fs::remove_file(extra)?;
    store.activate(&first)?;

    let elsewhere = repository().join("target/game-store-elsewhere");
    clear(&elsewhere)?;
    let elsewhere = Store::open(&elsewhere)?;
    assert!(matches!(
        elsewhere.activate(&second),
        Err(StoreError::Refused(_))
    ));
    assert_eq!(elsewhere.active()?, None);
    Ok(())
}

/// What `Functions.add(2, 3)` answers in the engine for this generation.
fn add(generation: &Generation, name: &str) -> Made<String> {
    let project = repository().join(["target/game-project-", name].concat());
    clear(&project)?;
    install(generation, &project)?;
    fixtures::prepare(&project, ("add", ""))?;
    let output = Command::new(godot()?)
        .args(["--headless", "--path"])
        .arg(&project)
        .output()?;
    let printed = String::from_utf8_lossy(&output.stdout).into_owned();
    let line = printed
        .lines()
        .find(|line| line.starts_with("ADD "))
        .ok_or_else(|| printed.clone())?;
    Ok(line.to_string())
}

#[test]
fn two_programs_built_at_once_in_one_store_keep_their_own_results() -> Outcome {
    let (_turn, root) = emptied()?;
    let good = generated()?;
    let changed = other(&good)?;
    let in_thread = |program: &Generated| -> Result<Generation, String> {
        let store = Store::open(&root).map_err(|error| error.to_string())?;
        let built = build(&store, program).map_err(|error| error.to_string())?;
        Ok(built.generation)
    };
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| in_thread(&good));
        let second = scope.spawn(|| in_thread(&changed));
        (first.join(), second.join())
    });
    let first = first.map_err(|_| "a build thread panicked")??;
    let second = second.map_err(|_| "a build thread panicked")??;
    assert_ne!(first.number(), second.number());
    assert_eq!(add(&first, "both-first")?, "ADD 5");
    assert_eq!(add(&second, "both-second")?, "ADD 1005");
    Ok(())
}

#[test]
fn a_program_built_again_after_another_is_built_from_its_own_sources() -> Outcome {
    let (_turn, root) = emptied()?;
    let (store, first, _) = two(&root)?;
    // Going back to what was built before takes its generation, loaded again.
    let back = build(&store, &generated()?)?;
    assert!(
        back.reused && back.spent.cargo.is_none(),
        "{:?}",
        back.spent
    );
    assert_eq!(back.generation, first);
    // Without its generation the first program has to be built again, where
    // the artifact of the second is the newest there is. A held generation
    // cannot be removed, so it is let go of first.
    let folder = root.join("generations").join(first.number().to_string());
    drop((back, first));
    fs::remove_dir_all(folder)?;
    let again = build(&store, &generated()?)?;
    assert!(!again.reused);
    assert_eq!(add(&again.generation, "built-again")?, "ADD 5");
    Ok(())
}

#[test]
fn a_cancelled_build_publishes_nothing() -> Outcome {
    let good = generated()?;
    let root = repository().join("target/game-cancel");
    clear(Path::new(&root))?;
    let store = Store::open(&root)?;
    let outcome = store.build(&good, Profile::Debug, &AtomicBool::new(true));
    assert!(
        matches!(outcome, Err(StoreError::Cargo(Failure::Cancelled))),
        "{outcome:?}"
    );
    assert_eq!(store.active()?, None);
    assert_eq!(fs::read_dir(root.join("generations"))?.count(), 0);
    Ok(())
}

/// The sample game: it has rules, so its crate links the cores.
fn with_cores() -> Made<Generated> {
    sample_of(None)
}

/// The sample game with only the tables of `kept`, when some are named.
fn sample_of(kept: Option<&[&str]>) -> Made<Generated> {
    let mut data =
        visual::document::decode(include_str!("../../../examples/action_sample/smith.fwdoc"))
            .map_err(|_| "the sample document does not decode")?;
    if let Some(kept) = kept {
        let of: Vec<_> = data
            .symbols
            .structures
            .iter()
            .filter(|held| kept.contains(&&*held.name))
            .map(|held| held.id)
            .collect();
        data.symbols.contents.retain(|held| {
            matches!(&held.what, visual::semantic::Held::Table(table) if of.contains(&table.of))
        });
    }
    let authoring = visual::authoring::Authoring::restore(&data)
        .map_err(|_| "the sample document does not restore")?;
    let generated = compiler::compile(&compiler::Input::capture(&authoring, |_| None)?)?;
    assert!(
        !generated.cores.is_empty(),
        "the sample did not link the cores"
    );
    Ok(generated)
}

/// The sample game with a state tree: its crate links the state runtime.
fn with_tree() -> Made<Generated> {
    use visual::semantic::{
        Act, Check, Content, Held, Query, RulePriority, StateTree, TreeRule, TreeTask, TreeWhen,
    };
    // One event the game names by its row alone, which a state then happens.
    let kill = r#"row "kill_wolf" struct=90 { 91 string "Event.Kill.Wolf" }"#;
    let rung = [kill, "\n", r#"row "rang" struct=90 { 91 string "" }"#].concat();
    let sample = include_str!("../../../examples/action_sample/smith.fwdoc").replace(kill, &rung);
    let mut data =
        visual::document::decode(&sample).map_err(|_| "the sample document does not decode")?;
    let smith = data
        .symbols
        .contents
        .iter()
        .find(|held| held.dialogue().is_some())
        .map(|held| held.id)
        .ok_or("the sample has no dialogue")?;
    let asked = visual::graph::SymbolId::new(data.next_symbol);
    data.symbols.contents.push(Content {
        id: asked,
        name: "Flank".into(),
        what: Held::Query(Query::default()),
    });
    data.next_symbol += 1;
    let mut tree = StateTree::new();
    let off = tree.add_child(0).ok_or("no state")?;
    let on = tree.add_child(0).ok_or("no state")?;
    if let Some(state) = tree.states.get_mut(off) {
        state.rules.push(TreeRule {
            id: 0,
            when: TreeWhen::Event("Pull".into()),
            to: u16::try_from(on)?,
            priority: RulePriority::High,
            reselect: false,
        });
    }
    if let Some(state) = tree.states.get_mut(on) {
        state.requires = vec!["Has.Key".into()];
        state.tags.push("State.Open".into());
        state.tasks.push(TreeTask::Game("Light".into()));
        state.asks = Check::Item {
            key: "herb".into(),
            at_least: 1,
        };
        state.tasks.push(TreeTask::Do(Act::TakeItem {
            key: "herb".into(),
            count: 1,
        }));
        state
            .tasks
            .push(TreeTask::Do(Act::QuestEvent("rang".into())));
        state.tasks.push(TreeTask::Talk(Some(smith)));
        state.tasks.push(TreeTask::Query(Some(asked), None));
        state.rules.push(TreeRule {
            id: 0,
            when: TreeWhen::Succeeded,
            to: u16::try_from(off)?,
            priority: RulePriority::Normal,
            reselect: false,
        });
    }
    data.symbols.contents.push(Content {
        id: visual::graph::SymbolId::new(data.next_symbol),
        name: "Lever".into(),
        what: Held::StateTree(tree),
    });
    data.next_symbol += 1;
    let authoring = visual::authoring::Authoring::restore(&data)
        .map_err(|_| "the document does not restore")?;
    Ok(compiler::compile(&compiler::Input::capture(
        &authoring,
        |_| None,
    )?)?)
}

#[test]
fn a_game_with_a_state_tree_builds_with_the_state_runtime() -> Outcome {
    let (_turn, root) = emptied()?;
    let store = Store::open(&root)?;
    let game = with_tree()?;
    let content = game
        .files
        .iter()
        .find(|file| file.path == "src/content.rs")
        .ok_or("no content")?;
    assert!(
        content
            .text
            .contains("states_godot::install(TREES, QUERIES);")
    );
    assert!(content.text.contains("super::LOCAL_EVENT_1.map"));
    assert!(content.text.contains("impl QueryCode for Query"));
    // Every state has a line of its own to stop at when it is entered.
    let mut entered = Vec::new();
    for position in game.positions() {
        let origin = game.map.origin(position.site.number());
        if let Some(compiler::Origin::State { state, .. }) = origin {
            let line = usize::try_from(position.line)?.checked_sub(1);
            let line = line.and_then(|line| content.text.lines().nth(line));
            assert!(position.stop && line.is_some_and(|line| line.contains("black_box")));
            entered.push(*state);
        }
    }
    entered.sort_unstable();
    assert_eq!(entered, [0, 1, 2]);
    build(&store, &game)?;
    Ok(())
}

/// A store keeps building whichever a document turns into: a general program, one
/// with only the rules or one with all the cores, and what was built is not disturbed.
#[test]
fn a_store_switches_between_a_game_with_the_cores_and_one_without_them() -> Outcome {
    let (_turn, root) = emptied()?;
    let store = Store::open(&root)?;
    let plain = generated()?;
    let linked = with_cores()?;
    let rules = sample_of(Some(&["Attribute", "Tag", "Effect", "Change", "Ability"]))?;
    let first = build(&store, &plain)?.generation;
    let second = build(&store, &linked)?.generation;
    let third = build(&store, &plain)?.generation;
    let alone = build(&store, &rules)?.generation;
    let fourth = build(&store, &linked)?.generation;
    // A generation is what its sources and cores are: the same program is the same generation.
    assert_ne!(first.number(), second.number());
    assert_eq!(third.number(), first.number());
    assert_eq!(fourth.number(), second.number());
    assert!(alone.number() != first.number() && alone.number() != second.number());
    // A build that fails leaves the generation that was active.
    store.activate(&alone)?;
    assert!(build(&store, &broken(&plain)?).is_err());
    assert_eq!(
        store.active()?.map(|held| held.number()),
        Some(alone.number())
    );
    store.activate(&fourth)?;
    assert_eq!(
        store.active()?.map(|held| held.number()),
        Some(fourth.number())
    );
    Ok(())
}

/// What a new project holds once its first state tree only waits: no tables,
/// no rules, nothing but the tree and the empty event graph.
const WAITING: &str = r#"frameworks-document 12
catalog core 1
document f62d2b40c0af875c2a246bfc84632dc1
graphs next=1
symbols next=1
statetree 0 "Lever"
state "Root" root
state "Broken" under=0
wait 1
end statetree
graph 0 "Event Graph"
counters nodes=0 edges=0 frames=0
layout
end graph
end document
"#;

#[test]
fn a_game_of_nothing_but_a_tree_that_waits_builds() -> Outcome {
    let (_turn, root) = emptied()?;
    let store = Store::open(&root)?;
    let data = visual::document::decode(WAITING).map_err(|_| "it does not decode")?;
    let authoring = visual::authoring::Authoring::restore(&data)
        .map_err(|_| "the document does not restore")?;
    let game = compiler::compile(&compiler::Input::capture(&authoring, |_| None)?)?;
    build(&store, &game)?;
    Ok(())
}
