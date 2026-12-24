//! The handwritten half of a combined game. A module of the project's
//! `rust_modules` folder: it is compiled into the one library of the game and
//! works on the same world as the compiled graph beside it. It strikes through
//! GAS_Core directly, calls the graph's class and is called by it, drives the
//! state trees of the document and reads what their queries found.

use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::signals::EventData;
use gas_core::world::{ActivationContext, ActivationError, GrantOptions};
use gas_godot::{AbilitySystemComponent, library, with_world};
use godot::classes::{INode, Node};
use godot::prelude::*;
use rpg_godot::DialogueRunner;
use states_godot::StateTreeRunner;
use std::cell::RefCell;
use std::rc::Rc;

/// The frame every query must have answered by.
const LAST: u32 = 120;

/// The pair the compiled graph strikes with, and the pair struck with by hand.
const DRAWN: (&str, &str) = ("Hero/AbilitySystemComponent", "Foe/AbilitySystemComponent");
const HAND: (&str, &str) = (
    "Rival/AbilitySystemComponent",
    "Mark/AbilitySystemComponent",
);

fn say(line: &str) {
    godot::global::print(&[GString::from(line).to_variant()]);
}

#[derive(GodotClass)]
#[class(init, base=Node)]
struct Hand {
    base: Base<Node>,
    frame: u32,
    failed: bool,
    done: bool,
    /// The queries that answered, with whether they found places.
    answered: Rc<RefCell<Vec<(String, bool)>>>,
    saved: PackedByteArray,
    mana: f64,
    /// How often a graph called this class.
    heard: u32,
}

#[godot_api]
impl Hand {
    /// What the graph of `Duel.witness` calls: a method of this module, offered
    /// to graphs once the project catalog is synchronised.
    #[func]
    fn heard(&mut self) -> bool {
        self.heard += 1;
        true
    }
}

impl Hand {
    /// Ask the graph to call back. The engine is let into this object while
    /// its own call is running.
    fn witness(&mut self) -> Option<bool> {
        let mut duel = self.base().try_get_node_as::<Node>("Duel")?;
        let here = NodePath::from("..").to_variant();
        let _reentrant = self.base_mut();
        duel.call("witness", &[here]).try_to::<bool>().ok()
    }

    fn note(&mut self, name: &str, holds: bool) {
        self.failed |= !holds;
        say(&[if holds { "ok " } else { "FAIL " }, name].concat());
    }

    fn component(&self, path: &str) -> Option<Gd<AbilitySystemComponent>> {
        self.base().try_get_node_as::<AbilitySystemComponent>(path)
    }

    fn runner(&self, path: &str) -> Option<Gd<StateTreeRunner>> {
        self.base().try_get_node_as::<StateTreeRunner>(path)
    }

    fn talking(&self) -> Option<bool> {
        let talk = self
            .base()
            .try_get_node_as::<DialogueRunner>("Keeper/Talk")?;
        Some(talk.bind().is_running())
    }

    fn value(&self, path: &str, name: &str) -> Option<f64> {
        let mut component = self.component(path)?.upcast::<Object>();
        let held = component.call("get_attribute", &[StringName::from(name).to_variant()]);
        held.try_to::<f64>().ok()
    }

    fn tagged(&self, path: &str, tag: &str) -> Option<bool> {
        let mut component = self.component(path)?.upcast::<Object>();
        let held = component.call("has_tag", &[StringName::from(tag).to_variant()]);
        held.try_to::<bool>().ok()
    }

    /// Everything a strike can change of a pair: mana paid, health taken and the
    /// cooldown that followed.
    fn pair(&self, (hero, foe): (&str, &str)) -> Option<(f64, f64, bool)> {
        Some((
            self.value(hero, "Mana")?,
            self.value(foe, "Health")?,
            self.tagged(hero, "Cooldown.Strike")?,
        ))
    }

    /// The strike as the compiled graph of the document makes it.
    fn by_graph(&self, (hero, foe): (&str, &str)) -> Option<bool> {
        let mut duel = self.base().try_get_node_as::<Node>("Duel")?;
        let from = |path: &str| NodePath::from(&["../", path].concat()).to_variant();
        duel.call("strike", &[from(hero), from(foe)])
            .try_to::<bool>()
            .ok()
    }

    /// The same strike written by hand against GAS_Core.
    fn by_hand(&self, (hero, foe): (&str, &str)) -> Option<Result<(), ActivationError>> {
        let entity = |path: &str| -> Option<EntityId> { self.component(path)?.bind().entity() };
        let (hero, foe) = (entity(hero)?, entity(foe)?);
        let definition = library()?.find_ability("Strike")?.clone();
        let granted: Option<AbilityHandle> =
            with_world(|world| world.grant(hero, &definition, GrantOptions::default()))
                .ok()?
                .ok();
        let handle = granted?;
        with_world(|world| {
            let mut event = EventData::new(world.table().find("Event.Strike")?);
            event.instigator = Some(hero);
            event.target = Some(foe);
            let context = ActivationContext::from_event(event);
            Some(world.try_activate(handle, context).map(|_| ()))
        })
        .ok()?
    }

    fn strikes(&mut self) {
        let untouched = Some((50.0, 100.0, false));
        self.note(
            "both_pairs_start_alike",
            self.pair(DRAWN) == untouched && self.pair(HAND) == untouched,
        );
        let drawn = self.by_graph(DRAWN);
        self.note("graph_strike_lands", drawn == Some(true));
        let hand = self.by_hand(HAND);
        self.note("hand_strike_lands", hand == Some(Ok(())));
        let struck = Some((30.0, 75.0, true));
        self.note("graph_pair_paid_and_hurt", self.pair(DRAWN) == struck);
        self.note(
            "both_routes_left_the_same",
            self.pair(DRAWN) == self.pair(HAND),
        );
        // Each route is refused by what the other one committed: one world.
        let waiting = Some(Err(ActivationError::OnCooldown));
        let crossed = self.by_hand(DRAWN);
        self.note("hand_is_refused_by_the_graph_cooldown", crossed == waiting);
        let crossed = self.by_graph(HAND);
        self.note(
            "graph_is_refused_by_the_hand_cooldown",
            crossed == Some(false),
        );
        self.note(
            "refusals_took_nothing",
            self.pair(DRAWN) == struck && self.pair(HAND) == struck,
        );
        let witnessed = self.witness();
        self.note(
            "the_graph_calls_handwritten",
            witnessed == Some(true) && self.heard == 1,
        );
    }

    fn start(&mut self) {
        for (path, looking) in [
            ("Deep/Runner", "the_scout_in_3d_starts_looking"),
            ("Flat/Runner", "the_scout_in_2d_starts_looking"),
        ] {
            let Some(mut runner) = self.runner(path) else {
                self.note(looking, false);
                continue;
            };
            let heard = Rc::clone(&self.answered);
            runner
                .signals()
                .query_answered()
                .connect(move |name, found| {
                    heard.borrow_mut().push((name.to_string(), found));
                });
            let started = runner.bind_mut().start();
            self.note(looking, started);
        }
        let Some(mut watch) = self.runner("Keeper/Watch") else {
            self.note("the_watch_is_there", false);
            return;
        };
        let started = watch.bind_mut().start();
        self.note("the_tree_starts", started);
        let greeting = self.state().as_deref() == Some("Greet") && self.talking() == Some(true);
        self.note("a_state_opens_a_dialogue", greeting);
    }

    fn state(&self) -> Option<String> {
        let watch = self.runner("Keeper/Watch")?;
        Some(watch.bind().active_state().to_string())
    }

    fn post(&mut self, event: &str) {
        let posted = self
            .runner("Keeper/Watch")
            .is_some_and(|mut watch| watch.bind_mut().post_event(event.into()));
        self.note("the_event_is_taken", posted);
    }

    fn alerted(&mut self) {
        let here = self.state().as_deref() == Some("Alert");
        self.note(
            "an_event_interrupts_the_dialogue",
            here && self.talking() == Some(false),
        );
        let marked = self.tagged("Keeper/AbilitySystemComponent", "State.Alert");
        self.note("the_state_grants_its_tag", marked == Some(true));
        if let Some(watch) = self.runner("Keeper/Watch") {
            self.saved = watch.bind().save_state();
        }
        let kept = !self.saved.is_empty() && self.state().as_deref() == Some("Alert");
        self.note("a_save_changes_nothing", kept);
        if let Some(mana) = self.value("Keeper/AbilitySystemComponent", "Mana") {
            self.mana = mana;
        }
        self.post("Calm");
    }

    fn restore(&mut self) {
        let again = self.state().as_deref() == Some("Greet") && self.talking() == Some(true);
        self.note("the_state_opens_it_again", again);
        let saved = self.saved.clone();
        let restored = self
            .runner("Keeper/Watch")
            .is_some_and(|mut watch| watch.bind_mut().restore_state(saved));
        self.note("the_record_is_restored", restored);
    }

    fn restored(&mut self) {
        let here = self.state().as_deref() == Some("Alert");
        let marked = self.tagged("Keeper/AbilitySystemComponent", "State.Alert");
        self.note(
            "the_restore_lands_where_it_saved",
            here && marked == Some(true),
        );
        let paid = self.value("Keeper/AbilitySystemComponent", "Mana");
        self.note("the_restore_costs_nothing", paid == Some(self.mana));
    }

    fn found(&mut self) {
        let answered = self.answered.borrow().clone();
        let both = ["Flank", "Surround"].iter().all(|wanted| {
            answered
                .iter()
                .any(|(name, found)| name == wanted && *found)
        });
        self.note("both_queries_found_places", both);
        let points = |path: &str, query: &str| {
            let runner = self.runner(path)?;
            let held = runner.bind().query_points(query.into());
            Some(held.as_slice().to_vec())
        };
        let deep = points("Deep/Runner", "Flank");
        let flat = points("Flat/Runner", "Surround");
        // Left of the wall the foe sees nothing, and beside it there is no room.
        let clear = deep.is_some_and(|held| {
            held.len() == 3 && held.iter().all(|at| at.x > 1.9 && at.y.abs() < 0.6)
        });
        self.note("the_wall_hides_points_in_3d", clear);
        // The nearest place is hidden and the next has no room: the third wins.
        let third = Vector3::new(229.3, -70.7, 0.0);
        let best = flat.is_some_and(|held| {
            held.len() == 1 && held.iter().all(|at| at.distance_to(third) < 1.0)
        });
        self.note("bodies_hide_points_in_2d", best);
    }
}

#[godot_api]
impl INode for Hand {
    fn physics_process(&mut self, _delta: f64) {
        if self.done {
            return;
        }
        self.frame += 1;
        match self.frame {
            2 => {
                self.strikes();
                self.start();
            }
            6 => self.post("Alarm"),
            12 => self.alerted(),
            18 => self.restore(),
            24 => self.restored(),
            _ => {}
        }
        let waiting = self.answered.borrow().len() < 2 && self.frame < LAST;
        if self.frame <= 24 || waiting {
            return;
        }
        self.found();
        self.done = true;
        say(if self.failed {
            "FAIL combined_sample"
        } else {
            "ok combined_sample_passed"
        });
        self.base().get_tree().quit();
    }
}
