//! A tree that looks for a place in a world with walls and ground to walk. The
//! answer comes over physics frames, so these runs are driven frame by frame:
//! one asker in 3D or 2D, a crowd of them on a slower physics clock, and a world
//! with nowhere to walk.

use super::{check, written};
use crate::drive::{junk, refusal};
use crate::{replaced, seeded, watch};
use gas_core::library::Library;
use gas_core::world::World;
use godot::classes::{Engine, Label3D, Node};
use godot::obj::Singleton;
use godot::prelude::*;
use states_core::query::{Context, Costs, Generator, Pick, Point, QueryCode, Space, Verdict};
use states_godot::StateTreeRunner;
use std::cell::RefCell;
use std::rc::Rc;

/// The frame the walk starts at: the first, before any navigation map is made.
const START: u32 = 1;
/// The frame it gives up at.
const LAST: u32 = 80;

pub(super) fn install(world: World) -> Option<()> {
    gas_godot::install(world, Library::default()).ok()?;
    states_godot::install(written::TREES, QUERIES);
    Some(())
}

/// The written queries these runs ask, and one about other nodes than the trees'.
static QUERIES: &[&dyn QueryCode] = &[
    &written::query_flank::Query,
    &written::query_surround::Query,
    &Friends,
    &seeded::Draw,
];

struct Friends;

impl QueryCode for Friends {
    fn name(&self) -> &'static str {
        "Friends"
    }

    fn hash(&self) -> u64 {
        1
    }

    fn space(&self) -> Space {
        Space::Plane
    }

    fn generator(&self) -> Generator {
        Generator::Around {
            radius: 10.0,
            per_target: 4,
        }
    }

    fn pick(&self) -> Pick {
        Pick::Best
    }

    fn about(&self) -> &'static str {
        "friends"
    }

    fn stages(&self) -> u8 {
        1
    }

    fn cost(&self, _: u8, costs: &Costs) -> u32 {
        costs.point
    }

    fn step(&self, _: u8, _: &mut Point, _: &mut Context<'_>) -> Verdict {
        Verdict::Keep
    }
}

#[derive(Default)]
pub(super) struct Look {
    frame: u32,
    held: bool,
    mode: String,
    /// Who was answered and whether places were found.
    answered: Rc<RefCell<Vec<(String, bool)>>>,
}

impl Look {
    fn askers(&self) -> &'static [&'static str] {
        if self.mode == "crowd" {
            &["Hero", "Second", "Third"]
        } else {
            &["Hero"]
        }
    }

    fn runner(root: &Gd<Node>, hero: &str) -> Option<Gd<StateTreeRunner>> {
        let path = [hero, "/Runner"].concat();
        root.try_get_node_as::<StateTreeRunner>(&path)
    }

    fn start(&mut self, root: &Gd<Node>) {
        self.held = true;
        if self.mode == "asked" {
            return self.ask(root);
        }
        for hero in self.askers() {
            let Some(mut runner) = Self::runner(root, hero) else {
                self.held = check("every_asker_is_there", false);
                continue;
            };
            let (heard, who) = (Rc::clone(&self.answered), String::from(*hero));
            runner
                .signals()
                .query_answered()
                .connect(move |_, found| heard.borrow_mut().push((who.clone(), found)));
            let started = runner.bind_mut().start();
            self.held &= check("a_scout_starts_looking", started);
            let saved = runner.bind().save_state();
            self.held &= check(
                "a_save_waits_for_the_query",
                saved.is_empty() && refusal(&runner) == "busy",
            );
            if self.mode.is_empty() {
                // A record that is refused must leave the look going.
                let restored = runner.bind_mut().restore_state(junk());
                self.held &= check("a_refused_restore_changes_nothing", !restored);
            }
            if self.mode == "two" {
                let second = runner.bind_mut().request_query("Friends".into());
                self.held &= check("it_asks_a_second_question", second);
            }
        }
    }

    /// A graph asks on its own, outside any state, of a tree that looks for nothing.
    fn ask(&mut self, root: &Gd<Node>) {
        let Some(mut runner) = Self::runner(root, "Hero") else {
            self.held = check("every_asker_is_there", false);
            return;
        };
        let early = runner.bind_mut().request_query("Flank".into());
        self.held &= check("a_stopped_runner_does_not_look", !early);
        let heard = Rc::clone(&self.answered);
        runner
            .signals()
            .query_answered()
            .connect(move |_, found| heard.borrow_mut().push((String::from("Hero"), found)));
        self.held &= check("the_tree_starts", runner.bind_mut().start());
        let mut foe = root.get_node_as::<Node>("Foe");
        foe.remove_from_group("foes");
        let unseen = !runner.bind_mut().request_query("Flank".into());
        self.held &= check("a_query_with_no_target_is_refused", unseen);
        foe.add_to_group("foes");
        let asked = runner.bind_mut().request_query("Flank".into());
        self.held &= check("a_query_is_asked_by_name", asked);
        let again = runner.bind_mut().request_query("Flank".into());
        let looking = runner.bind().query_answer("Flank".into()) == "looking";
        self.held &= check("one_at_a_time_and_it_says_it_is_looking", !again && looking);
        let saved = runner.bind().save_state();
        self.held &= check(
            "a_query_asked_by_hand_holds_a_save",
            saved.is_empty() && refusal(&runner) == "busy",
        );
        let restored = runner.bind_mut().restore_state(junk());
        self.held &= check(
            "and_holds_a_restore",
            !restored && refusal(&runner) == "busy",
        );
    }

    /// One physics frame; what every check said once there is nothing left.
    pub(super) fn step(&mut self, root: &Gd<Node>) -> Option<bool> {
        self.frame += 1;
        if self.frame == 1 {
            self.mode = std::env::var_os("STATES_CHECK_LOOK")
                .map(|mode| mode.to_string_lossy().into_owned())
                .into_iter()
                .collect();
            if self.mode == "crowd" {
                Engine::singleton().set_physics_ticks_per_second(30);
            }
        }
        if self.frame == START && self.mode == "seeded" {
            // It says for itself how it went.
            self.frame = LAST;
            godot::task::spawn(seeded::drive(root.clone()));
            return None;
        }
        if self.frame == START && self.mode == "watch" {
            self.frame = LAST;
            godot::task::spawn(watch::drive(root.clone()));
            return None;
        }
        if self.frame == START {
            self.start(root);
            return None;
        }
        if self.frame == START + 1 && self.mode == "crowd" {
            // Gone while its query is at work: after its first step, before
            // the next one.
            if let Some(third) = root.get_node_or_null("Third") {
                third.free();
            }
        }
        let waited = match self.mode.as_str() {
            "crowd" | "two" => 2,
            _ => self.askers().len(),
        };
        let waiting = self.answered.borrow().len() < waited && self.frame < LAST;
        if self.frame <= START || self.frame > LAST || waiting {
            return None;
        }
        self.frame = LAST;
        Some(self.judge(root) && self.held)
    }

    fn judge(&self, root: &Gd<Node>) -> bool {
        let Some(mut runner) = Self::runner(root, "Hero") else {
            return false;
        };
        let answered = self.answered.borrow().clone();
        let name = if self.mode == "flat" || self.mode == "two" {
            "Surround"
        } else {
            "Flank"
        };
        let settled = runner.bind().query_answer(name.into()) != "looking";
        let settled = check("no_query_is_left_waiting", settled);
        if self.mode == "asked" {
            let held = asked(&mut runner, &answered) && self.held && settled;
            // Every request of the runner is gone by now.
            return replaced::full_service(root) && held;
        }
        let mut held = match self.mode.as_str() {
            "flat" => surrounded(&runner),
            "crowd" => crowded(root, &answered),
            "lost" => lost(&runner, &answered),
            "island" => cut_off(&runner),
            "two" => kept_apart(&runner),
            _ => flanked(&runner),
        };
        held &= settled;
        if self.mode != "lost" {
            let found = !answered.is_empty() && answered.iter().all(|answer| answer.1);
            held &= check("the_query_found_places", found);
        }
        // Leaving while it looks drops the request.
        runner.bind_mut().stop();
        let again = runner.bind_mut().start();
        runner.bind_mut().stop();
        held & check("a_runner_may_leave_while_looking", again)
    }
}

/// The answer arrives by the signal, is ranked, and another can be dropped.
fn asked(runner: &mut Gd<StateTreeRunner>, answered: &[(String, bool)]) -> bool {
    let ranked = runner.bind().query_answer("Flank".into()) == "ranked";
    let mut held = check("it_answers_and_ranks", answered.len() == 1 && ranked);
    held &= check("the_places_are_kept", said(runner, "Flank").len() == 3);
    let asked = runner.bind_mut().request_query("Flank".into());
    let dropped = runner.bind_mut().cancel_query("Flank".into());
    let none = !runner.bind_mut().cancel_query("Flank".into());
    held &= check("a_pending_query_can_be_dropped", asked && dropped && none);
    let last = runner.bind().query_answer("Flank".into()) == "ranked";
    runner.bind_mut().stop();
    held & check("a_dropped_query_leaves_the_last_answer", last)
}

/// Three places beside a wall that hides what is left of it from the foe, and
/// every candidate drawn with its score or what dropped it.
fn flanked(runner: &Gd<StateTreeRunner>) -> bool {
    let points = said(runner, "Flank");
    let mut held = check("it_keeps_the_best_three", points.len() == 3);
    // Left of the wall the foe sees nothing, and beside it there is no room.
    let clear = points.as_slice().iter().all(|at| at.x > 1.9);
    held &= check("a_wall_hides_and_crowds_points", clear);
    let ground = points.as_slice().iter().all(|at| at.y.abs() < 0.6);
    held &= check("points_are_on_the_ground_to_walk", ground);
    let labels = drawn(runner);
    let count = |start: &str| labels.iter().filter(|text| text.starts_with(start)).count();
    let all = labels.len() == 15 && count("> ") == 3 && count("x ") > 0;
    held & check("each_candidate_is_drawn_with_what_became_of_it", all)
}

/// Of the places round the foe the nearest is hidden by one body and the next
/// has no room for another, so the third wins.
fn surrounded(runner: &Gd<StateTreeRunner>) -> bool {
    let points = said(runner, "Surround");
    let best = points.as_slice().first().copied();
    let third = Vector3::new(229.3, -70.7, 0.0);
    let held = best.is_some_and(|best| best.distance_to(third) < 1.0);
    check(
        "a_flat_world_hides_and_crowds_points",
        points.len() == 1 && held,
    )
}

/// Each question looks at its own nodes, though one runner asked both at once.
fn kept_apart(runner: &Gd<StateTreeRunner>) -> bool {
    let foe = surrounded(runner);
    let friends = said(runner, "Friends");
    let near = |at: &Vector3| at.x < -250.0;
    foe & check(
        "the_second_question_is_about_the_friends",
        !friends.is_empty() && friends.as_slice().iter().all(near),
    )
}

/// Two askers get the same places, which reserves none, and the one that left
/// is never answered.
fn crowded(root: &Gd<Node>, answered: &[(String, bool)]) -> bool {
    let points = |hero| Look::runner(root, hero).map(|runner| said(&runner, "Flank"));
    let (first, second) = (points("Hero"), points("Second"));
    let same = first.is_some() && first == second;
    let mut held = check("two_askers_get_the_same_places", same);
    let gone = answered.iter().all(|answer| answer.0 != "Third");
    held &= check("the_one_that_left_is_not_answered", gone);
    held & check("it_is_gone", root.get_node_or_null("Third").is_none())
}

/// Ground with no way to it is left out, however good its place would be.
fn cut_off(runner: &Gd<StateTreeRunner>) -> bool {
    let points = said(runner, "Flank");
    let here = points.as_slice().iter().all(|at| at.x < 3.3);
    check(
        "a_place_with_no_way_to_it_is_left_out",
        !points.is_empty() && here,
    )
}

/// With nowhere to walk the query finds nothing and the task fails.
fn lost(runner: &Gd<StateTreeRunner>, answered: &[(String, bool)]) -> bool {
    let nothing = answered.first().is_some_and(|answer| !answer.1);
    let empty = said(runner, "Flank").is_empty();
    check("nowhere_to_walk_finds_nothing", nothing && empty)
}

fn said(runner: &Gd<StateTreeRunner>, query: &str) -> PackedVector3Array {
    let points = runner.bind().query_points(query.into());
    let text = points.as_slice().iter().map(ToString::to_string);
    let answer = runner.bind().query_answer(query.into()).to_string();
    let places = text.collect::<Vec<_>>().join(" ");
    let line = ["points ", &answer, " ", &places].concat();
    godot::global::print(&[line.to_variant()]);
    points
}

/// The texts of the labels the runner draws.
fn drawn(runner: &Gd<StateTreeRunner>) -> Vec<String> {
    let node = runner.clone().upcast::<Node>();
    let holders = (0..node.get_child_count()).filter_map(|at| node.get_child(at));
    holders
        .flat_map(|holder| {
            let labels = (0..holder.get_child_count()).filter_map(move |at| holder.get_child(at));
            labels.filter_map(|label| label.try_cast::<Label3D>().ok())
        })
        .map(|label| label.get_text().to_string())
        .collect()
}
