//! What the bag, the journal and the conversation say about themselves, heard
//! by connecting to their signals, as a compiled graph hears them.

use godot::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Default)]
struct Heard {
    items: u32,
    state: Vec<(String, i64)>,
    progressed: u32,
    completed: u32,
    ready: u32,
    lines: Vec<(i64, String)>,
    input: u32,
    waits: Vec<f64>,
    events: Vec<i64>,
    ended: u32,
    granted: u32,
    committed: u32,
    attributes: Vec<(String, f64, f64)>,
    /// Every signal received, by the class that raised it and its name.
    received: BTreeMap<(String, String), Reception>,
    /// Receptions so far, of any signal.
    arrivals: u32,
}

/// One signal as it was received: how many times, the place of the first among every
/// reception of the run, and what the first one said.
struct Reception {
    times: u32,
    first: u32,
    said: String,
}

/// The signals of the bag, of the journal and of the conversation.
const BAG: [&str; 1] = ["items_changed"];
const JOURNAL: [&str; 5] = [
    "quest_state_changed",
    "objective_progressed",
    "objective_completed",
    "quest_ready",
    "reward_events_lost",
];
const TALK: [&str; 7] = [
    "line_shown",
    "choices_shown",
    "wait_started",
    "event_awaited",
    "input_requested",
    "dialogue_ended",
    "action_refused",
];

/// Those of the hero's component.
const HERO: [&str; 33] = [
    "ability_granted",
    "ability_committed",
    "attribute_changed",
    "ability_actor_info_changed",
    "generic_confirmed",
    "generic_cancelled",
    "ability_spec_changed",
    "active_effect_stack_changed",
    "active_effect_stack_overflowed",
    "active_effect_refreshed",
    "active_effect_time_changed",
    "active_effect_inhibition_changed",
    "effect_requirement_cycle_aborted",
    "live_magnitude_cycle_aborted",
    "effect_application_refused",
    "ability_runtime_ended",
    "gameplay_effect_removal_finished",
    "tag_added",
    "tag_removed",
    "tag_count_changed",
    "tag_or_child_count_changed",
    "tag_or_child_presence_changed",
    "effect_applied_to_target",
    "effect_received",
    "gameplay_effect_executed",
    "gameplay_effect_application_finished",
    "active_effect_added",
    "active_effect_removed",
    "ability_activated",
    "ability_activation_failed",
    "ability_activation_failed_with_tag",
    "gameplay_event_received",
    "cue_executed",
];

pub struct Ears(Rc<RefCell<Heard>>);

fn hear(
    object: &Gd<Node>,
    signal: &str,
    heard: &Rc<RefCell<Heard>>,
    on: impl Fn(&mut Heard, &[&Variant]) + 'static,
) {
    let held = Rc::clone(heard);
    let call = Callable::from_fn(signal.to_string(), move |args: &[&Variant]| {
        on(&mut held.borrow_mut(), args);
    });
    object.clone().upcast::<Object>().connect(signal, &call);
}

/// An argument as the record names it: an object by its class, the rest as written.
fn told(argument: &Variant) -> String {
    match argument.try_to::<Gd<Object>>() {
        Ok(object) => object.get_class().to_string(),
        Err(_) => argument.stringify().to_string(),
    }
}

/// Records every reception of `signal` raised by `object`.
fn tally(object: &Gd<Node>, signal: &str, heard: &Rc<RefCell<Heard>>) {
    let key = (object.get_class().to_string(), signal.to_string());
    hear(object, signal, heard, move |h, args| {
        h.arrivals += 1;
        let first = h.arrivals;
        let held = h.received.entry(key.clone()).or_insert_with(|| {
            let said: Vec<String> = args.iter().map(|held| told(held)).collect();
            Reception {
                times: 0,
                first,
                said: said.join(", "),
            }
        });
        held.times += 1;
    });
}

fn number(args: &[&Variant], at: usize) -> i64 {
    match args.get(at).map(|held| held.try_to::<i64>()) {
        Some(Ok(held)) => held,
        _ => -1,
    }
}

fn text(args: &[&Variant], at: usize) -> String {
    match args.get(at) {
        Some(held) => held.stringify().to_string(),
        None => String::new(),
    }
}

impl Ears {
    pub fn connect(bag: &Gd<Node>, journal: &Gd<Node>, talk: &Gd<Node>, hero: &Gd<Node>) -> Self {
        let heard = Rc::new(RefCell::new(Heard::default()));
        hear(bag, "items_changed", &heard, |h, _| h.items += 1);
        hear(journal, "quest_state_changed", &heard, |h, a| {
            h.state.push((text(a, 0), number(a, 1)));
        });
        hear(journal, "objective_progressed", &heard, |h, _| {
            h.progressed += 1;
        });
        hear(journal, "objective_completed", &heard, |h, _| {
            h.completed += 1;
        });
        hear(journal, "quest_ready", &heard, |h, _| h.ready += 1);
        hear(talk, "line_shown", &heard, |h, a| {
            h.lines.push((number(a, 0), text(a, 1)));
        });
        hear(talk, "input_requested", &heard, |h, _| h.input += 1);
        hear(talk, "wait_started", &heard, |h, a| {
            let seconds = match a.first().map(|held| held.try_to::<f64>()) {
                Some(Ok(held)) => held,
                _ => -1.0,
            };
            h.waits.push(seconds);
        });
        hear(talk, "event_awaited", &heard, |h, a| {
            h.events.push(number(a, 0));
        });
        hear(talk, "dialogue_ended", &heard, |h, _| h.ended += 1);
        hear(hero, "ability_granted", &heard, |h, _| h.granted += 1);
        hear(hero, "ability_committed", &heard, |h, _| h.committed += 1);
        hear(hero, "attribute_changed", &heard, |h, a| {
            let number = |at: usize| match a.get(at).map(|held| held.try_to::<f64>()) {
                Some(Ok(held)) => held,
                _ => f64::NAN,
            };
            h.attributes.push((text(a, 0), number(1), number(2)));
        });
        for (object, signals) in [
            (hero, HERO.as_slice()),
            (bag, BAG.as_slice()),
            (journal, JOURNAL.as_slice()),
            (talk, TALK.as_slice()),
        ] {
            for signal in signals {
                tally(object, signal, &heard);
            }
        }
        Self(heard)
    }

    /// Records the receptions of one more signal, of a node made later.
    pub fn follow(&self, object: &Gd<Node>, signal: &str) {
        tally(object, signal, &self.0);
    }

    /// How many times `signal` was raised since the start.
    pub fn count(&self, signal: &str) -> u32 {
        let heard = self.0.borrow();
        let named = heard
            .received
            .iter()
            .filter(|((_, name), _)| name == signal);
        named.map(|(_, held)| held.times).sum()
    }

    /// What the first reception of `signal` said, if it was raised.
    pub fn said(&self, signal: &str) -> Option<String> {
        let heard = self.0.borrow();
        let mut named = heard
            .received
            .iter()
            .filter(|((_, name), _)| name == signal);
        named.next().map(|(_, held)| held.said.clone())
    }

    /// Prints what was received: class, signal, times, the place of the first and its
    /// arguments.
    pub fn tell(&self) {
        for ((class, signal), held) in &self.0.borrow().received {
            let line = [
                "signal ",
                class,
                " ",
                signal,
                " times=",
                &held.times.to_string(),
                " first=",
                &held.first.to_string(),
                " args=(",
                &held.said,
                ")",
            ]
            .concat();
            godot::global::print(&[GString::from(&line).to_variant()]);
        }
    }

    /// What was heard once everything ran, as receipts (name, holds).
    pub fn report(&self) -> Vec<(&'static str, bool)> {
        let heard = self.0.borrow();
        let said = |text: &str| heard.lines.iter().any(|(_, line)| line == text);
        let state = |quest: &str, wanted: i64| {
            heard
                .state
                .iter()
                .any(|(name, state)| name == quest && *state == wanted)
        };
        vec![
            ("heard_items_changed", heard.items > 0),
            ("heard_quest_accepted", state("gather_herbs", 2)),
            ("heard_quest_completed", state("gather_herbs", 3)),
            ("heard_objective_progress", heard.progressed > 0),
            ("heard_objective_completed", heard.completed > 0),
            ("heard_quest_ready", heard.ready > 0),
            (
                "heard_line_with_its_speaker",
                heard.lines.contains(&(2, "What is your name?".into())),
            ),
            (
                "heard_the_line_with_the_name",
                said("Well met, Ada. Visit 1."),
            ),
            ("heard_input_requested", heard.input > 0),
            (
                "heard_wait_started",
                heard.waits.iter().any(|s| (*s - 0.05).abs() < 1e-6),
            ),
            ("heard_event_awaited", heard.events == vec![7]),
            ("heard_dialogue_ended", heard.ended > 0),
            ("heard_ability_granted", heard.granted == 1),
            ("heard_ability_committed_twice", heard.committed == 2),
            (
                "heard_mana_paid",
                heard
                    .attributes
                    .iter()
                    .any(|(name, old, new)| name == "Mana" && *old == 50.0 && *new == 30.0),
            ),
        ]
    }
}
