//! A query that makes its points around its targets keeps the actor it chose in
//! an actor variable, once or while it keeps looking, and keeps none when it
//! finds none.

use crate::check;
use gas_core::library::Library;
use gas_core::world::World;
use godot::classes::{Node, Node3D};
use godot::prelude::*;
use states_core::query::{Context, Costs, Generator, Pick, Point, QueryCode, Space, Verdict};
use states_core::{
    Board, Compiled, Duty, Facts, Failed, Level, Move, Priority, Reads, Selection, Sight, StateId,
    TreeCode, Value,
};
use states_godot::StateTreeRunner;

pub(crate) fn install(world: World) -> Option<()> {
    gas_godot::install(world, Library::default()).ok()?;
    states_godot::install(TREES, QUERIES);
    Some(())
}

static TREES: &[&dyn TreeCode] = &[&Hunt];
static QUERIES: &[&dyn QueryCode] = &[&Nearest];

/// Four places around each prey, the nearer to the asker the better.
struct Nearest;

impl QueryCode for Nearest {
    fn name(&self) -> &'static str {
        "Nearest"
    }
    fn hash(&self) -> u64 {
        1
    }
    fn space(&self) -> Space {
        Space::Volume
    }
    fn generator(&self) -> Generator {
        Generator::Around {
            radius: 1.0,
            per_target: 4,
        }
    }
    fn pick(&self) -> Pick {
        Pick::Best
    }
    fn about(&self) -> &'static str {
        "prey"
    }
    fn stages(&self) -> u8 {
        1
    }
    fn cost(&self, _: u8, costs: &Costs) -> u32 {
        costs.point
    }
    fn step(&self, _: u8, at: &mut Point, context: &mut Context<'_>) -> Verdict {
        let apart = states_core::query::distance(context.asked.origin, at.at);
        Verdict::Score(1.0, 1.0 / (1.0 + apart))
    }
}

/// One state that asks once into `first` and keeps looking into `prey`.
struct Hunt;

impl TreeCode for Hunt {
    fn name(&self) -> &'static str {
        "Hunt"
    }
    fn hash(&self) -> u64 {
        1
    }
    fn state_names(&self) -> &'static [&'static str] {
        &["Root"]
    }
    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }
    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[
            ("first", Value::Actor(None)),
            ("prey", Value::Actor(None)),
            ("seen", Value::Flag(false)),
        ]
    }
    fn conditions_read(&self) -> Reads {
        Reads::default()
    }
    fn held(&self, _: StateId) -> &'static [u16] {
        &[]
    }
    fn path(&self, leaf: StateId) -> Option<&'static [StateId]> {
        (leaf.0 == 0).then_some(&[StateId(0)][..])
    }
    fn start(&self, select: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<Move<StateId>> {
        select.go(&[StateId(0)], 0)
    }
    fn transition(
        &self,
        _: Priority,
        _: &mut Selection<'_, Compiled>,
        _: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        None
    }
    fn tasks(&self, _: StateId) -> usize {
        2
    }
    fn duty(&self, _: StateId, task: u8) -> Option<Duty> {
        Some(if task == 0 {
            Duty::Query("Nearest", Some(0))
        } else {
            let sight = Sight {
                into: Some(1),
                seen: Some(2),
                distance: None,
                unseen: None,
            };
            Duty::Watch("Nearest", sight)
        })
    }
    fn enter(&self, _: StateId, board: &mut Board) {
        board.open_duty(StateId(0), 0);
        board.open_duty(StateId(0), 1);
    }
    fn tick(&self, _: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if level.every(0.1) {
            board.ask_again(StateId(0), 1);
        }
    }
}

async fn frames(root: &Gd<Node>) {
    let tree = root.get_tree();
    for _ in 0..30 {
        tree.signals().physics_frame().to_future().await;
    }
}

/// Whether the variable names the actor of the node at `path`.
fn names(root: &Gd<Node>, runner: &mut Gd<StateTreeRunner>, variable: &str, path: &str) -> bool {
    let held = runner.call("actor_variable", &[variable.to_variant()]);
    let held = held.try_to::<Gd<Node>>().ok();
    let wanted = root.try_get_node_as::<Node>(path);
    let found = |node: &Gd<Node>| gas_godot::find_for_node(node).map(|held| held.instance_id());
    held.as_ref().and_then(found).is_some()
        && held.as_ref().and_then(found) == wanted.as_ref().and_then(found)
}

fn number(runner: &Gd<StateTreeRunner>, name: &str) -> f64 {
    runner.bind().number_variable(name.into())
}

pub(crate) async fn drive(root: Gd<Node>) -> bool {
    let mut runner = root.get_node_as::<StateTreeRunner>("Hero/Runner");
    let mut held = check("a_hunter_starts", runner.bind_mut().start());
    frames(&root).await;
    let asked = names(&root, &mut runner, "first", "Near");
    held &= check("a_query_keeps_the_actor_it_chose", asked);
    let watched = names(&root, &mut runner, "prey", "Near");
    held &= check("a_watch_keeps_the_actor_it_sees", watched);

    let mut near = root.get_node_as::<Node3D>("Near");
    near.queue_free();
    frames(&root).await;
    let next = names(&root, &mut runner, "prey", "Far");
    held &= check("a_freed_actor_gives_way_to_the_next", next);

    root.get_node_as::<Node>("Far").remove_from_group("prey");
    frames(&root).await;
    let none = number(&runner, "prey") == 0.0 && number(&runner, "seen") == 0.0;
    held &= check("nothing_found_names_no_actor", none);

    // A node with no ability system is no actor.
    root.get_node_as::<Node>("Stone").add_to_group("prey");
    frames(&root).await;
    let stone = number(&runner, "prey") == 0.0 && number(&runner, "seen") == 0.0;
    held & check("a_node_of_no_actor_is_not_kept", stone)
}
