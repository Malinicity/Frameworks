//! State trees written as the Rust of their runtime. What is written is kept
//! in the tests of `states_core`, which compile and run it.

use visual::graph::{Float, SymbolId};
use visual::semantic::{
    Act, Amount, Beat, Check, Content, Dialogue, Held, Measure, Query, QueryField, QueryGenerator,
    QueryPick, QueryTest, REMOVED, RowRef, RulePriority, StateTree, Symbols, TagAsk, TestPart,
    Then, TreeNeed, TreeRule, TreeState, TreeTask, TreeValue, TreeVariable, TreeWhen,
};

#[path = "cases/bound.rs"]
mod bound;
#[path = "cases/choices.rs"]
mod choices;
#[path = "cases/entry.rs"]
mod entry;
#[path = "cases/linked.rs"]
mod linked;
#[path = "cases/picks.rs"]
mod picks;
#[path = "cases/relay.rs"]
mod relay;
#[path = "cases/scoped.rs"]
mod scoped;
#[path = "cases/variables.rs"]
mod variables;
#[path = "cases/watching.rs"]
mod watching;

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The rows named as the editor names them, by the tables of the document.
fn named(mut symbols: Symbols) -> Symbols {
    let rows = visual::semantic::RowIndex::of([&symbols]);
    for content in &mut symbols.contents {
        content.what.name_rows(&rows, None);
    }
    symbols
}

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
    TreeRule {
        id: 0,
        when,
        to,
        priority,
        reselect: false,
    }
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
        ..StateTree::default()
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
        combat.requires = vec!["Can.Fight".into()];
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
        ..StateTree::default()
    };
    if let Some(greet) = tree.states.get_mut(1) {
        greet.tasks.push(TreeTask::Talk(Some(smith)));
        greet.rules.push(rule(TreeWhen::Succeeded, 2, Normal));
        greet.rules.push(rule(TreeWhen::Failed, 3, Normal));
    }
    if let Some(pay) = tree.states.get_mut(2) {
        let give = Act::GiveItem {
            key: 0.into(),
            count: 2,
        };
        pay.tasks.push(TreeTask::Do(give));
        pay.tasks.push(TreeTask::Do(Act::StartQuest(0.into())));
        // Nobody has that many keys: it fails, and the state does not.
        let greedy = Act::TakeItem {
            key: 0.into(),
            count: 99,
        };
        pay.tasks.push(TreeTask::Do(greedy));
        pay.toggle_optional(2);
        pay.rules.push(rule(TreeWhen::Succeeded, 3, Normal));
    }
    if let Some(shut) = tree.states.get_mut(3) {
        let again = TreeWhen::Event("Again".into());
        shut.rules.push(rule(again, 1, Normal));
    }
    tree.variables = vec![TreeVariable {
        id: 0,
        name: "keys".into(),
        start: TreeValue::Items(0.into()),
    }];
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
        ..StateTree::default()
    };
    if let Some(closed) = tree.states.get_mut(1) {
        let open = TreeWhen::Event("Open".into());
        closed.rules.push(rule(open, 2, RulePriority::Normal));
    }
    if let Some(opened) = tree.states.get_mut(2) {
        opened.asks = Check::Item {
            key: 0.into(),
            at_least: 1,
        };
        opened.tags.push("State.Open".into());
        let take = Act::TakeItem {
            key: 0.into(),
            count: 1,
        };
        opened.tasks.push(TreeTask::Do(take));
        opened.tasks.push(TreeTask::Do(Act::StartQuest(0.into())));
    }
    tree
}

/// Places round a foe: seen from it, with room, a way there and nearer to it.
fn flank() -> Result<Query, &'static str> {
    let mut query = Query {
        bound: Vec::new(),
        targets: "foes".into(),
        mask: 2,
        generator: QueryGenerator::of("cone").map_err(|_| "cone")?,
        tests: Vec::new(),
        pick: QueryPick::Top(3),
        ..Query::default()
    };
    for word in ["distance", "path", "visible", "free", "project", "height"] {
        let what = Measure::of(word).map_err(|_| "measure")?;
        query.tests.push(QueryTest::new(what));
    }
    let edits = [
        (QueryField::Test(0, TestPart::Curve), "inverse"),
        (QueryField::Test(1, TestPart::Weight), "0.5"),
        (QueryField::Test(2, TestPart::Low), "0.5"),
        (QueryField::Test(2, TestPart::High), "1.5"),
        (QueryField::Test(5, TestPart::From), "asker"),
        (QueryField::Test(5, TestPart::Weight), "0"),
        (QueryField::Test(5, TestPart::Low), "-1"),
        (QueryField::Test(5, TestPart::High), "2"),
    ];
    for (field, text) in edits {
        query.set(field, text).map_err(|_| "set")?;
    }
    Ok(query)
}

/// Places round a foe in a flat world: seen, with room and a way, nearest first.
fn surround() -> Result<Query, &'static str> {
    let mut query = Query {
        bound: Vec::new(),
        volume: false,
        targets: "foes".into(),
        mask: 2,
        generator: QueryGenerator::of("around").map_err(|_| "around")?,
        tests: Vec::new(),
        pick: QueryPick::Best,
        issued: 0,
    };
    for word in ["distance", "visible", "free", "path", "project"] {
        let what = Measure::of(word).map_err(|_| "measure")?;
        query.tests.push(QueryTest::new(what));
    }
    let edits = [
        (QueryField::Number(0), "100"),
        (QueryField::Test(0, TestPart::From), "asker"),
        (QueryField::Test(0, TestPart::Curve), "inverse"),
        (QueryField::Test(0, TestPart::High), "1000"),
        (QueryField::Test(1, TestPart::From), "asker"),
        (QueryField::Test(2, TestPart::Low), "16"),
        (QueryField::Test(3, TestPart::High), "1000"),
        (QueryField::Test(3, TestPart::Weight), "0"),
    ];
    for (field, text) in edits {
        query.set(field, text).map_err(|_| "set")?;
    }
    Ok(query)
}

/// Trees and queries, numbered from one.
fn symbols_with(trees: Vec<(&str, StateTree)>, queries: Vec<(&str, Query)>) -> Symbols {
    let mut out = symbols(trees);
    let next = u32::try_from(out.contents.len()).map_or(1, |held| held + 1);
    for (at, (name, query)) in (next..).zip(queries) {
        out.contents.push(Content {
            id: SymbolId::new(at),
            name: name.into(),
            what: Held::Query(query),
        });
    }
    out
}

/// A scout that looks for a place as soon as it starts.
fn scout(name: &str, query: SymbolId) -> StateTree {
    let mut tree = StateTree {
        states: vec![state(name, None)],
        ..StateTree::default()
    };
    if let Some(root) = tree.states.first_mut() {
        root.tasks.push(TreeTask::Query(Some(query), None));
    }
    tree
}

/// Fights while at least half its health is left, else runs; both read from
/// the game, never written.
fn triage() -> Result<StateTree, &'static str> {
    let mut tree = StateTree {
        states: vec![
            state("Triage", None),
            state("Fight", Some(0)),
            state("Flee", Some(0)),
        ],
        ..StateTree::default()
    };
    tree.variables = vec![
        TreeVariable {
            id: 0,
            name: "health".into(),
            start: TreeValue::Ratio(0.into(), 1.into()),
        },
        TreeVariable {
            id: 0,
            name: "rage".into(),
            start: TreeValue::Attribute(2.into()),
        },
        TreeVariable {
            id: 0,
            name: "keys".into(),
            start: TreeValue::Items(0.into()),
        },
    ];
    if let Some(fight) = tree.states.get_mut(1) {
        fight.needs = Some(TreeNeed {
            variable: 0,
            at_least: Float::new(0.5).ok_or("not finite")?,
        });
    }
    Ok(tree)
}

/// Strikes while the game names a prey, else searches.
fn hunt() -> Result<StateTree, &'static str> {
    let mut tree = StateTree {
        issued: 0,
        states: vec![
            state("Hunt", None),
            state("Strike", Some(0)),
            state("Search", Some(0)),
        ],
        variables: vec![TreeVariable {
            id: 0,
            name: "prey".into(),
            start: TreeValue::Actor,
        }],
    };
    let one = Float::new(1.0).ok_or("not finite")?;
    if let Some(strike) = tree.states.get_mut(1) {
        strike.needs = Some(TreeNeed {
            variable: 0,
            at_least: one,
        });
        strike.tasks.push(TreeTask::Aim {
            ability: 0.into(),
            event: 0.into(),
            target: 0,
        });
    }
    if let Some(search) = tree.states.get_mut(2) {
        search
            .rules
            .push(rule(TreeWhen::Tick, 1, RulePriority::Normal));
    }
    Ok(tree)
}

/// One state for each way tags are asked, and one for whoever fits none.
fn nerves() -> StateTree {
    let asked = |name, matching, tags: &[&str]| TreeState {
        requires: tags.iter().map(|tag| Box::from(*tag)).collect(),
        matching,
        ..state(name, Some(0))
    };
    StateTree {
        states: vec![
            state("Nerves", None),
            asked("Alert", TagAsk::All, &["Is.Armed", "Is.Scared"]),
            asked("Calm", TagAsk::Absent, &["Is.Hurt", "Is.Scared"]),
            asked("Uneasy", TagAsk::Any, &["Is.Hurt", "Is.Scared"]),
            state("Lost", Some(0)),
        ],
        ..StateTree::default()
    }
}

fn golden() -> Result<Symbols, &'static str> {
    let trees = vec![
        ("Guard", guard()?),
        ("Chest", chest()),
        ("Scout", scout("Scout", SymbolId::new(17))),
        ("Stalk", scout("Stalk", SymbolId::new(18))),
        ("Timer", choices::timer()?),
        ("Bare", choices::bare()),
        ("Every", choices::every()?),
        ("Watch", choices::watch()),
        ("Door", relay::door()),
        ("Counter", variables::counter(SymbolId::new(17))?),
        ("Chooser", picks::chooser()?),
        ("Step", linked::step()?),
        ("Caller", linked::caller(SymbolId::new(12))?),
        ("Hunt", hunt()?),
        ("Nerves", nerves()),
        ("Triage", triage()?),
    ];
    let mut out = symbols_with(
        trees,
        vec![
            ("Flank", flank()?),
            ("Surround", surround()?),
            ("Blank", choices::sparse(&[])?),
            ("Near", choices::sparse(&["distance", "height"])?),
            ("Spread", choices::shaped("annulus", "square", "random")?),
            ("Lattice", choices::shaped("grid", "constant", "top")?),
        ],
    );
    // Numbered after the queries, which the trees above name by number.
    let later = [
        ("Volley", linked::volley()?),
        ("Shooter", linked::shooter(SymbolId::new(23))),
        ("Squad", linked::squad(SymbolId::new(24))),
    ];
    for (id, (name, tree)) in (23..).zip(later) {
        out.contents.push(Content {
            id: SymbolId::new(id),
            name: name.into(),
            what: Held::StateTree(tree),
        });
    }
    out.contents.push(Content {
        id: SymbolId::new(26),
        name: "Warden".into(),
        what: Held::StateTree(scoped::warden()),
    });
    out.contents.push(Content {
        id: SymbolId::new(27),
        name: "Gate".into(),
        what: Held::StateTree(entry::gate()),
    });
    out.contents.push(Content {
        id: SymbolId::new(28),
        name: "Party".into(),
        what: Held::StateTree(entry::party(SymbolId::new(27))),
    });
    out.contents.push(Content {
        id: SymbolId::new(29),
        name: "Lookout".into(),
        what: Held::StateTree(watching::lookout(SymbolId::new(17))?),
    });
    scoped::effects(&mut out);
    Ok(out)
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
    compiler::content(&named(symbols.clone()))?.ok_or("nothing was written")
}

#[test]
fn a_wait_with_a_deviation_waits_what_is_drawn_for_it() -> Outcome {
    let mut tree = guard()?;
    let held = tree.states.get_mut(4).ok_or("no state")?;
    held.tasks = vec![TreeTask::WaitAbout(
        Amount::Fixed(seconds(1.0)?),
        Amount::Fixed(seconds(0.5)?),
    )];
    let text = written(&symbols_with(vec![("Guard", tree)], Vec::new()))?;
    let wanted = "let over = level.elapsed() >= level.about(0, 1_f64, 0.5_f64);";
    assert!(text.contains(wanted), "{text}");
    Ok(())
}

#[test]
fn a_document_without_trees_writes_nothing() {
    assert_eq!(compiler::content(&Symbols::default()), Ok(None));
}

#[test]
fn what_is_written_for_a_tree_is_what_states_core_runs() -> Outcome {
    let text = written(&golden()?)?;
    assert_eq!(text, std::fs::read_to_string(GOLDEN)?);
    assert_eq!(written(&stalled())?, std::fs::read_to_string(STALL)?);
    Ok(())
}

#[test]
#[ignore = "rewrites the source that states_core compiles"]
fn rewrite_what_states_core_runs() -> Outcome {
    let text = written(&golden()?)?;
    std::fs::write(GOLDEN, text)?;
    std::fs::write(STALL, written(&stalled())?)?;
    Ok(())
}

/// The method has no default, so tree code cannot leave it out by mistake.
#[test]
fn every_written_tree_says_what_it_reads_even_when_that_is_nothing() -> Outcome {
    let text = written(&golden()?)?;
    let trees = text.matches("impl TreeCode for").count();
    assert!(trees > 0);
    assert_eq!(text.matches("fn conditions_read(").count(), trees);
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
    let with = |symbols: &Symbols, root: TreeState| {
        let mut symbols = symbols.clone();
        let tree = StateTree {
            states: vec![root],
            ..StateTree::default()
        };
        symbols.contents.push(Content {
            id: SymbolId::new(held.next_symbol),
            name: "Stall".into(),
            what: Held::StateTree(tree),
        });
        compiler::content(&named(symbols))
    };
    let takes = |key| {
        let mut root = state("Root", None);
        let act = Act::TakeItem {
            key: RowRef::Number(key),
            count: 1,
        };
        root.tasks.push(TreeTask::Do(act));
        root
    };
    assert!(with(&held.symbols, takes(0))?.is_some());
    let refused = Err("A state names an item that is not in the table of items.");
    assert_eq!(with(&held.symbols, takes(999)), refused);
    let scored = |row| {
        let mut root = state("Root", None);
        root.pick = visual::semantic::TreePick::Highest;
        let mut child = state("A", Some(0));
        child.score = visual::semantic::TreeScore::Attribute(RowRef::Number(row));
        let tree = StateTree {
            states: vec![root, child],
            ..StateTree::default()
        };
        let mut symbols = held.symbols.clone();
        symbols.contents.push(Content {
            id: SymbolId::new(held.next_symbol),
            name: "Stall".into(),
            what: Held::StateTree(tree),
        });
        compiler::content(&named(symbols))
    };
    assert!(scored(1)?.is_some());
    assert_eq!(
        scored(0),
        Err(
            "A state asks for an attribute that is not in the table of attributes. Attributes count from 1."
        )
    );
    let asks = |key| {
        let mut root = state("Root", None);
        root.asks = Check::Attribute {
            key: RowRef::Number(key),
            at_least: 1,
        };
        root
    };
    let none = Err(
        "A state asks for an attribute that is not in the table of attributes. Attributes count from 1.",
    );
    assert!(with(&held.symbols, asks(1))?.is_some());
    assert_eq!(with(&held.symbols, asks(0)), none);
    // A game with only attributes: what its trees ask is checked just the same.
    let mut rules = held.symbols.clone();
    let named = rules.structures.iter().find(|of| *of.name == *"Attribute");
    let attribute = named.map(|of| of.id);
    rules
        .contents
        .retain(|held| matches!(&held.what, Held::Table(table) if Some(table.of) == attribute));
    assert!(with(&rules, asks(1))?.is_some());
    assert_eq!(with(&rules, asks(0)), none);
    Ok(())
}
#[test]
fn a_state_that_looks_for_a_place_names_a_query_that_is_there() -> Outcome {
    let tree = scout("Scout", SymbolId::new(9));
    let refused = compiler::content(&symbols(vec![("Scout", tree)]));
    assert_eq!(
        refused,
        Err("A state runs a query that is not in the document.")
    );
    Ok(())
}

#[test]
fn cheap_tests_run_first_and_a_projection_holds_what_follows_it_back() -> Outcome {
    let text = written(&symbols_with(Vec::new(), vec![("Flank", flank()?)]))?;
    let at = |what: &str| text.find(what).ok_or("a test is not written");
    let order = [
        at("distance(context.asked.target, at.at)")?,
        at("context.free(")?,
        at("context.seen(raised(context.asked.target, 1.5_f64), raised(at.at, 0.5_f64))")?,
        at("context.walked(")?,
        at("context.projected(at)")?,
        at("rise(context.asked.origin, at.at)")?,
    ];
    assert!(order.is_sorted(), "{order:?}\n{text}");
    Ok(())
}

#[test]
fn a_query_asks_for_its_targets_only_when_something_reads_them() -> Outcome {
    let asked = |query: Query| -> Result<String, &'static str> {
        let text = written(&symbols_with(Vec::new(), vec![("Look", query)]))?;
        let body = text.split("about(&self) -> &'static str").nth(1);
        let group = body.and_then(|body| body.split('"').nth(1));
        group.map(str::to_owned).ok_or("no group is written")
    };
    let mut query = Query {
        bound: Vec::new(),
        tests: vec![QueryTest::new(Measure::Free)],
        ..Query::default()
    };
    assert_eq!(asked(query.clone())?, "");
    query.tests.push(QueryTest::new(Measure::Distance));
    assert_eq!(asked(query)?, "targets");
    assert_eq!(asked(surround()?)?, "foes");
    Ok(())
}

#[test]
fn only_a_query_around_its_targets_keeps_an_actor() -> Outcome {
    let keeping = |query: Query| {
        let mut tree = scout("Scout", SymbolId::new(2));
        tree.variables.push(TreeVariable {
            id: 0,
            name: "prey".into(),
            start: TreeValue::Actor,
        });
        let task = tree
            .states
            .first_mut()
            .and_then(|root| root.tasks.first_mut());
        if let Some(task) = task {
            *task = TreeTask::Query(Some(SymbolId::new(2)), Some(0));
        }
        written(&symbols_with(vec![("Scout", tree)], vec![("Look", query)]))
    };
    assert_eq!(
        keeping(flank()?),
        Err("A state keeps the actor of a query that does not make its points around its targets.")
    );
    assert!(keeping(surround()?).is_ok());
    Ok(())
}

/// The distance is to the place of the tree that says it, wherever that place
/// ends up once a tree that runs it is written as one with it.
#[test]
fn a_distance_is_to_the_place_of_its_own_tree() -> Outcome {
    let variable = |name: &str, start| TreeVariable {
        id: 0,
        name: name.into(),
        start,
    };
    let held = |to| StateTree {
        issued: 0,
        states: vec![state("Root", None)],
        variables: vec![
            variable("home", TreeValue::Place),
            variable("away", TreeValue::Distance(to)),
        ],
    };
    let running = |inner: SymbolId| {
        let mut root = state("Guard", None);
        root.runs = Some(visual::semantic::TreeLink::new(inner));
        StateTree {
            issued: 0,
            states: vec![root],
            variables: vec![variable("count", TreeValue::Whole(0))],
        }
    };
    let written = |trees: Vec<(&str, StateTree)>| {
        let contents = (1..).zip(trees).map(|(id, (name, tree))| Content {
            id: SymbolId::new(id),
            name: name.into(),
            what: Held::StateTree(tree),
        });
        let symbols = Symbols {
            contents: contents.collect(),
            ..Symbols::default()
        };
        compiler::content(&named(symbols))
    };
    let text = written(vec![("Leash", held(0))])?.ok_or("nothing written")?;
    assert!(text.contains("(1, Derived::Distance(0))"), "{text}");
    let both = vec![("Leash", held(0)), ("Post", running(SymbolId::new(1)))];
    let text = written(both)?.ok_or("nothing written")?;
    assert!(text.contains("(2, Derived::Distance(1))"), "{text}");
    assert_eq!(
        written(vec![("Leash", held(REMOVED))]),
        Err("A distance is to a place that was removed or not chosen.")
    );
    Ok(())
}

#[test]
fn a_variable_read_from_the_game_names_a_row_the_tables_hold() -> Outcome {
    let sample = include_str!("../../../examples/action_sample/smith.fwdoc");
    let held = visual::document::decode(sample).map_err(|_| "the sample does not decode")?;
    let with = |start| {
        let tree = StateTree {
            issued: 0,
            states: vec![state("Root", None)],
            variables: vec![TreeVariable {
                id: 0,
                name: "read".into(),
                start,
            }],
        };
        let mut symbols = held.symbols.clone();
        symbols.contents.push(Content {
            id: SymbolId::new(held.next_symbol),
            name: "Stall".into(),
            what: Held::StateTree(tree),
        });
        compiler::content(&named(symbols))
    };
    let written = with(TreeValue::Ready(0.into()))?.ok_or("nothing written")?;
    assert!(written.contains("(0, Derived::Ready(0))"), "{written}");
    assert_eq!(
        with(TreeValue::Ready(999.into())),
        Err("A state names an ability that is not in the table of abilities.")
    );
    assert_eq!(
        with(TreeValue::Items(999.into())),
        Err("A state names an item that is not in the table of items.")
    );
    let none = Err(
        "A state asks for an attribute that is not in the table of attributes. Attributes count from 1.",
    );
    assert_eq!(with(TreeValue::Attribute(0.into())), none);
    assert_eq!(with(TreeValue::Ratio(1.into(), 999.into())), none);
    Ok(())
}

#[test]
fn a_tree_that_still_points_at_what_was_removed_does_not_compile() -> Outcome {
    let sample = include_str!("../../../examples/action_sample/smith.fwdoc");
    let held = visual::document::decode(sample).map_err(|_| "the sample does not decode")?;
    let with = |spoil: &dyn Fn(&mut StateTree)| {
        let mut tree = StateTree {
            issued: 0,
            states: vec![state("Root", None), state("Next", Some(0))],
            variables: Vec::new(),
        };
        spoil(&mut tree);
        let mut symbols = held.symbols.clone();
        symbols.contents.push(Content {
            id: SymbolId::new(held.next_symbol),
            name: "Stall".into(),
            what: Held::StateTree(tree),
        });
        compiler::content(&symbols)
    };
    assert!(with(&|_| {}).is_ok());
    let goes = with(&|tree| {
        tree.states[1]
            .rules
            .push(rule(TreeWhen::Tick, REMOVED, RulePriority::Normal));
    });
    assert_eq!(goes, Err("A rule goes to a state that was removed."));
    let uses = with(&|tree| {
        tree.states[0].needs = Some(TreeNeed {
            variable: REMOVED,
            at_least: Float::default(),
        });
    });
    assert_eq!(uses, Err("A state uses a variable that was removed."));
    Ok(())
}

#[test]
fn a_record_is_read_only_by_the_tree_whose_parts_it_was_written_from() -> Outcome {
    let sample = include_str!("../../../examples/action_sample/smith.fwdoc");
    let held = visual::document::decode(sample).map_err(|_| "the sample does not decode")?;
    let written = |tree: StateTree| {
        let mut symbols = held.symbols.clone();
        symbols.contents.push(Content {
            id: SymbolId::new(held.next_symbol),
            name: "Stall".into(),
            what: Held::StateTree(tree),
        });
        compiler::content(&symbols)?.ok_or("nothing written")
    };
    let mut tree = StateTree {
        issued: 0,
        states: vec![state("Root", None), state("Next", Some(0))],
        variables: Vec::new(),
    };
    assert!(tree.number());
    let first = written(tree.clone())?;
    // A name is only a label.
    let mut renamed = tree.clone();
    renamed.states[1].name = "Other".into();
    let hash = |text: &str| {
        let after = text
            .split_once("mod tree_stall")
            .and_then(|(_, tree)| tree.split_once("fn hash(&self) -> u64 {"));
        after
            .and_then(|(_, rest)| rest.split_once('}'))
            .map(|(hash, _)| hash.to_string())
    };
    let was = hash(&first).ok_or("no hash")?;
    assert_eq!(hash(&written(renamed)?), Some(was.clone()));
    // Another state in the same place is not the one a record named.
    assert!(tree.remove(1));
    tree.add_child(0).ok_or("no child")?;
    tree.states[1].name = "Next".into();
    assert!(tree.number());
    assert_ne!(hash(&written(tree)?), Some(was));
    Ok(())
}

#[test]
fn a_projection_is_paid_as_a_projection() -> Outcome {
    let text = written(&symbols_with(Vec::new(), vec![("Flank", flank()?)]))?;
    assert!(text.contains("costs.project"));
    Ok(())
}
