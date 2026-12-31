//! A query asked with no state tree running, as `RunEQSQuery` asks one, and a
//! tree that reads how far its actor is from a place. The query is used through
//! the engine alone, as a graph uses it.

use super::check;
use gas_core::library::Library;
use gas_core::world::World;
use godot::classes::{Node, Node3D};
use godot::prelude::*;
use states_core::query::{Context, Costs, Generator, Pick, Point, QueryCode, Space, Verdict};
use states_core::{
    Board, Compiled, Derived, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId,
    TreeCode, Value,
};
use states_godot::{QueryRunner, StateTreeRunner};
use std::cell::RefCell;
use std::rc::Rc;

/// The frame it reads what was heard at.
const LAST: u32 = 20;

pub(super) fn install(world: World) -> Option<()> {
    gas_godot::install(world, Library::default()).ok()?;
    states_godot::install(TREES, QUERIES);
    Some(())
}

static TREES: &[&dyn TreeCode] = &[&Tether];
static QUERIES: &[&dyn QueryCode] = &[&Circle];

/// Eight places five units around whoever asks.
struct Circle;

impl QueryCode for Circle {
    fn name(&self) -> &'static str {
        "Circle"
    }
    fn hash(&self) -> u64 {
        1
    }
    fn space(&self) -> Space {
        Space::Volume
    }
    fn generator(&self) -> Generator {
        Generator::Ring {
            radius: 5.0,
            count: 8,
        }
    }
    fn pick(&self) -> Pick {
        Pick::TopK(8)
    }
    fn stages(&self) -> u8 {
        0
    }
    fn cost(&self, _: u8, costs: &Costs) -> u32 {
        costs.point
    }
    fn step(&self, _: u8, _: &mut Point, _: &mut Context<'_>) -> Verdict {
        Verdict::Keep
    }
}

/// A tree that only knows where home is and how far it is from it.
struct Tether;

impl TreeCode for Tether {
    fn name(&self) -> &'static str {
        "Tether"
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
            ("Home", Value::Place([0.0; 3])),
            ("Away", Value::Number(0.0)),
        ]
    }
    fn derived(&self) -> &'static [(u16, Derived)] {
        &[(1, Derived::Distance(0))]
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
        0
    }
    fn enter(&self, _: StateId, _: &mut Board) {}
    fn tick(&self, _: StateId, _: &mut Level<'_, Failed>, _: &mut Board) {}
}

#[derive(Default)]
pub(super) struct Alone {
    frame: u32,
    held: bool,
    /// What each answer said.
    heard: Rc<RefCell<Vec<bool>>>,
    /// The node of the one-off ask.
    once: Option<InstanceId>,
}

impl Alone {
    fn start(&mut self, root: &Gd<Node>) {
        self.held = self.distance(root);
        let mut asker = root.get_node_as::<Node>("Hero/Asker");
        let heard = Rc::clone(&self.heard);
        let hear = Callable::from_fn("hear", move |told| {
            let found = told.first().and_then(|found| found.try_to::<bool>().ok());
            heard.borrow_mut().push(found == Some(true));
        });
        let joined = asker.has_signal("finished") && {
            asker.connect("finished", &hear) == godot::global::Error::OK
        };
        self.held &= check("a_query_runner_tells_its_answer", joined);
        let asked = joined && asker.call("run", &[]).try_to::<bool>().ok() == Some(true);
        self.held &= check("a_query_is_asked_with_no_tree_running", asked);
        let hero = root.get_node_as::<Node>("Hero");
        let mut once = QueryRunner::ask(&hero, "Circle", 0);
        let joined = once
            .as_mut()
            .is_some_and(|once| once.connect("finished", &hear) == godot::global::Error::OK);
        self.held &= check("a_query_is_asked_from_rust_with_no_node_of_it", joined);
        self.once = once.map(|once| once.instance_id());
        let unknown = QueryRunner::ask(&hero, "Nowhere", 0);
        self.held &= check("an_unknown_query_is_refused", unknown.is_none());
    }

    /// The tree reads the distance from the runner's body to home.
    fn distance(&mut self, root: &Gd<Node>) -> bool {
        let mut runner = root.get_node_as::<StateTreeRunner>("Hero/Runner");
        let mut hero = root.get_node_as::<Node3D>("Hero");
        let started = runner.bind_mut().start();
        let mut held = check("a_tree_that_reads_a_distance_starts", started);
        let away = |runner: &Gd<StateTreeRunner>| runner.bind().number_variable("Away".into());
        held &= check("an_unwritten_place_is_no_distance", away(&runner).is_nan());
        let home = Vector3::new(2.0, 0.0, 0.0);
        let written = runner.bind_mut().set_place_variable("Home".into(), home);
        held &= check("home_is_written", written);
        held &= check("the_distance_to_home_is_read", away(&runner) == 3.0);
        hero.set_position(Vector3::new(2.0, 4.0, 0.0));
        held &= check("it_follows_the_body", away(&runner) == 4.0);
        hero.set_position(Vector3::new(2.0, 0.0, 3.0));
        let mut lost = root.get_node_as::<StateTreeRunner>("Bodiless/Runner");
        let refused = !lost.bind_mut().start();
        held & check("a_distance_needs_a_body", refused)
    }

    /// The verdict, once the query answered or too many frames went by.
    pub(super) fn step(&mut self, root: &Gd<Node>) -> Option<bool> {
        self.frame += 1;
        if self.frame == 1 {
            self.start(root);
            return None;
        }
        if self.frame != LAST {
            return None;
        }
        let mut asker = root.get_node_as::<Node>("Hero/Asker");
        let found = *self.heard.borrow() == [true, true];
        let mut held = self.held & check("both_queries_found_places", found);
        let gone = self
            .once
            .is_some_and(|once| Gd::<Node>::try_from_instance_id(once).is_err());
        held &= check("a_one_off_ask_leaves_no_node", gone);
        if found {
            let points = asker.call("points", &[]);
            let points = points.try_to::<PackedVector3Array>().ok();
            let from = Vector3::new(2.0, 0.0, 3.0);
            let around = points.is_some_and(|points| {
                let mut around = points.as_slice().iter();
                points.len() == 8 && around.all(|at| (at.distance_to(from) - 5.0).abs() < 1e-3)
            });
            held &= check("they_are_around_the_asker", around);
            let answer = asker.call("answer", &[]).to_string();
            held &= check("the_answer_is_told", answer == "ranked");
        }
        Some(held)
    }
}
