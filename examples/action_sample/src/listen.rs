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
    /// How many times each signal named in `HERO` was raised.
    counts: BTreeMap<String, u32>,
}

/// Signals of the hero's component and of the conversation that are only counted.
const HERO: [&str; 30] = [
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

/// Those of the conversation.
const TALK: [&str; 2] = ["choices_shown", "action_refused"];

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
        for (object, signals) in [(hero, HERO.as_slice()), (talk, TALK.as_slice())] {
            for signal in signals {
                let kept = (*signal).to_string();
                let on = move |h: &mut Heard, _: &[&Variant]| {
                    *h.counts.entry(kept.clone()).or_insert(0) += 1;
                };
                hear(object, signal, &heard, on);
            }
        }
        Self(heard)
    }

    /// How many times `signal` was raised since the start.
    pub fn count(&self, signal: &str) -> u32 {
        match self.0.borrow().counts.get(signal) {
            Some(times) => *times,
            None => 0,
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
