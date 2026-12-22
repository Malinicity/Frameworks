//! State trees written as the Rust of their runtime. What is written is kept
//! in the tests of `states_core`, which compile and run it.

use visual::graph::{Float, SymbolId};
use visual::semantic::{
    Act, Beat, Check, Content, Dialogue, Held, RulePriority, StateTree, Symbols, Then, TreeRule,
    TreeState, TreeTask, TreeWhen,
};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// What the check library of `states_godot` includes: a dialogue and the tree
/// that runs it, as the compiler writes them.
const STALL: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../states_godot/examples/states_check/stall.rs"
);

const GOLDEN: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../states_core/tests/generated/trees.rs"
);

fn state(name: &str, parent: Option<u16>) -> TreeState {
    TreeState {
        name: name.into(),
        parent,
        ..TreeState::default()
    }
}

fn rule(when: TreeWhen, to: u16, priority: RulePriority) -> TreeRule {
    TreeRule { when, to, priority }
}

fn seconds(value: f64) -> Result<Float, &'static str> {
    Float::new(value).ok_or("not finite")
}

/// A guard: idle until engaged; attacks in the game's hands; recovers, and
/// dies at any time.
fn guard() -> Result<StateTree, &'static str> {
    use RulePriority::{Critical, Normal};
    let mut tree = StateTree {
        states: vec![
            state("Alive", None),
            state("Idle", Some(0)),
            state("Combat", Some(0)),
            state("Attack", Some(2)),
            state("Recover", Some(2)),
            state("Dead", Some(0)),
        ],
    };
    let die = TreeWhen::Event("Die".into());
    let engage = TreeWhen::Event("Engage".into());
    if let Some(alive) = tree.states.get_mut(0) {
        alive.rules.push(rule(die, 5, Critical));
    }
    if let Some(idle) = tree.states.get_mut(1) {
        idle.rules.push(rule(engage, 2, Normal));
    }
    if let Some(combat) = tree.states.get_mut(2) {
        combat.tags.push("State.Combat".into());
        combat.requires = "Can.Fight".into();
    }
    if let Some(attack) = tree.states.get_mut(3) {
        attack.tasks.push(TreeTask::Game("Swing".into()));
        attack.rules.push(rule(TreeWhen::Succeeded, 4, Normal));
        attack.rules.push(rule(TreeWhen::Failed, 1, Normal));
    }
    if let Some(recover) = tree.states.get_mut(4) {
        recover.tasks.push(TreeTask::Wait(seconds(0.5)?));
        recover.rules.push(rule(TreeWhen::Succeeded, 3, Normal));
        let after = TreeWhen::After(seconds(2.0)?);
        recover.rules.push(rule(after, 1, Normal));
    }
    Ok(tree)
}

/// A stall: the smith talks, then pays in keys and sends on an errand.
fn stall(smith: SymbolId) -> StateTree {
    use RulePriority::Normal;
    let mut tree = StateTree {
        states: vec![
            state("Stall", None),
            state("Greet", Some(0)),
            state("Pay", Some(0)),
            state("Shut", Some(0)),
        ],
    };
    if let Some(greet) = tree.states.get_mut(1) {
        greet.tasks.push(TreeTask::Talk(Some(smith)));
        greet.rules.push(rule(TreeWhen::Succeeded, 2, Normal));
        greet.rules.push(rule(TreeWhen::Failed, 3, Normal));
    }
    if let Some(pay) = tree.states.get_mut(2) {
        let give = Act::GiveItem { key: 0, count: 2 };
        pay.tasks.push(TreeTask::Do(give));
        pay.tasks.push(TreeTask::Do(Act::StartQuest(0)));
        pay.rules.push(rule(TreeWhen::Succeeded, 3, Normal));
    }
    if let Some(shut) = tree.states.get_mut(3) {
        let again = TreeWhen::Event("Again".into());
        shut.rules.push(rule(again, 1, Normal));
    }
    tree
}

/// A chest: it opens to whoever holds its key, takes it and starts a quest.
fn chest() -> StateTree {
    let mut tree = StateTree {
        states: vec![
            state("Chest", None),
            state("Closed", Some(0)),
            state("Opened", Some(0)),
        ],
    };
    if let Some(closed) = tree.states.get_mut(1) {
        let open = TreeWhen::Event("Open".into());
        closed.rules.push(rule(open, 2, RulePriority::Normal));
    }
    if let Some(opened) = tree.states.get_mut(2) {
        opened.asks = Check::Item {
            key: 0,
            at_least: 1,
        };
        opened.tags.push("State.Open".into());
        let take = Act::TakeItem { key: 0, count: 1 };
        opened.tasks.push(TreeTask::Do(take));
        opened.tasks.push(TreeTask::Do(Act::StartQuest(0)));
    }
    tree
}

fn symbols(trees: Vec<(&str, StateTree)>) -> Symbols {
    let mut symbols = Symbols::default();
    for (at, (name, tree)) in (1..).zip(trees) {
        symbols.contents.push(Content {
            id: SymbolId::new(at),
            name: name.into(),
            what: Held::StateTree(tree),
        });
    }
    symbols
}

fn stalled() -> Symbols {
    let smith = SymbolId::new(1);
    let line = Beat::Say {
        speaker: 1,
        text: "Two keys for an errand.".into(),
        then: Then::End,
    };
    let mut symbols = Symbols::default();
    symbols.contents.push(Content {
        id: smith,
        name: "Smith".into(),
        what: Held::Dialogue(Dialogue { beats: vec![line] }),
    });
    symbols.contents.push(Content {
        id: SymbolId::new(2),
        name: "Stall".into(),
        what: Held::StateTree(stall(smith)),
    });
    symbols
}

fn written(symbols: &Symbols) -> Result<String, &'static str> {
    compiler::content(symbols)?.ok_or("nothing was written")
}

#[test]
fn a_document_without_trees_writes_nothing() {
    assert_eq!(compiler::content(&Symbols::default()), Ok(None));
}

#[test]
fn what_is_written_for_a_tree_is_what_states_core_runs() -> Outcome {
    let text = written(&symbols(vec![("Guard", guard()?), ("Chest", chest())]))?;
    assert_eq!(text, std::fs::read_to_string(GOLDEN)?);
    assert_eq!(written(&stalled())?, std::fs::read_to_string(STALL)?);
    Ok(())
}

#[test]
#[ignore = "rewrites the source that states_core compiles"]
fn rewrite_what_states_core_runs() -> Outcome {
    let text = written(&symbols(vec![("Guard", guard()?), ("Chest", chest())]))?;
    std::fs::write(GOLDEN, text)?;
    std::fs::write(STALL, written(&stalled())?)?;
    Ok(())
}

#[test]
fn a_saved_record_is_kept_by_names_alone_and_broken_by_structure() -> Outcome {
    let hash = |tree: StateTree| -> Result<String, &'static str> {
        let text = written(&symbols(vec![("Guard", tree)]))?;
        let mut lines = text.lines().skip_while(|line| !line.contains("fn hash"));
        Ok(lines.nth(1).ok_or("no hash")?.trim().to_owned())
    };
    let plain = hash(guard()?)?;
    let mut renamed = guard()?;
    if let Some(idle) = renamed.states.get_mut(1) {
        idle.name = "Waiting".into();
    }
    assert_eq!(hash(renamed)?, plain);
    let mut moved = guard()?;
    moved.shift(1, false).ok_or("not moved")?;
    assert_ne!(hash(moved)?, plain);
    Ok(())
}

#[test]
fn trees_whose_names_compile_alike_are_refused() -> Outcome {
    let twice = symbols(vec![("Gate A", guard()?), ("gate_a", guard()?)]);
    assert!(compiler::content(&twice).is_err());
    Ok(())
}
#[test]
fn a_state_that_runs_a_dialogue_names_one_that_is_there() -> Outcome {
    let mut tree = chest();
    let opened = tree.states.get_mut(2).ok_or("no state")?;
    opened.tasks.push(TreeTask::Talk(None));
    let refused = compiler::content(&symbols(vec![("Chest", tree.clone())]));
    assert_eq!(refused, Err("A state runs a dialogue that is not chosen."));
    let opened = tree.states.get_mut(2).ok_or("no state")?;
    opened.tasks.pop();
    opened.tasks.push(TreeTask::Talk(Some(SymbolId::new(99))));
    let refused = compiler::content(&symbols(vec![("Chest", tree)]));
    assert_eq!(
        refused,
        Err("A state runs a dialogue that is not in the document.")
    );
    Ok(())
}

#[test]
fn a_state_names_rows_the_tables_of_the_game_hold() -> Outcome {
    let sample = include_str!("../../../examples/action_sample/smith.fwdoc");
    let held = visual::document::decode(sample).map_err(|_| "the sample does not decode")?;
    let with = |key: u32| {
        let mut symbols = held.symbols.clone();
        let mut tree = StateTree::new();
        if let Some(root) = tree.states.first_mut() {
            root.tasks
                .push(TreeTask::Do(Act::TakeItem { key, count: 1 }));
        }
        symbols.contents.push(Content {
            id: SymbolId::new(held.next_symbol),
            name: "Stall".into(),
            what: Held::StateTree(tree),
        });
        compiler::content(&symbols)
    };
    assert!(with(0)?.is_some());
    let refused = Err("A state names something that is not in the tables of the game.");
    assert_eq!(with(999), refused);
    Ok(())
}
