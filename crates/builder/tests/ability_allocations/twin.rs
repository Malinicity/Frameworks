//! `Drill` written by hand against the core, with every rule found before it
//! runs: what the core itself asks for while the same calls are made.

use gas_core::effects::{EffectDefinition, EffectQuery};
use gas_core::identity::{AttributeId, TaskId};
use gas_core::signals::EventData;
use gas_core::tags::{Operator, TagId, TagQuery, TagQueryExpression};
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, Comparison, Flow, Outcome, Removal, Wait, Wake, World,
};
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone)]
struct Rules {
    cue: TagId,
    strike: TagId,
    braced: TagId,
    ask: TagId,
    health: AttributeId,
    hurt: Rc<EffectDefinition>,
    tagged: Rc<EffectQuery>,
    every: Rc<EffectQuery>,
}

struct Twin {
    rules: Rules,
    /// The wait that is armed and how many went before it.
    armed: Cell<Option<(TaskId, u8)>>,
}

impl Twin {
    fn wait(&self, cx: &mut AbilityCx<'_>, step: u8) -> Flow {
        let rules = &self.rules;
        let wait = match step {
            0 => Wait::Repeat {
                interval: 0.1,
                times: 2,
            },
            1 => Wait::Event {
                tag: rules.strike,
                once: true,
                exact: false,
                from: None,
            },
            2 => Wait::TagAdded {
                tag: rules.braced,
                on: None,
            },
            3 => Wait::TagRemoved {
                tag: rules.braced,
                on: None,
            },
            4 => Wait::Attribute {
                attribute: rules.health,
                on: None,
            },
            5 => Wait::AttributeThreshold {
                attribute: rules.health,
                comparison: Comparison::LessOrEqual,
                value: 100_000.0,
                immediately: true,
            },
            6 => Wait::EffectApplied {
                query: Some(Rc::clone(&rules.tagged)),
                on: None,
                periodic: false,
                once: true,
            },
            _ => Wait::EffectRemoved {
                which: Removal::Matching(Rc::clone(&rules.every)),
                on: None,
            },
        };
        match cx.wait(wait) {
            Ok(task) => {
                self.armed.set(Some((task, step)));
                Flow::Waiting
            }
            Err(_) => Flow::Returned,
        }
    }

    fn send(cx: &mut AbilityCx<'_>, tag: TagId, magnitude: f64) {
        let owner = cx.entity();
        let mut event = EventData::new(tag);
        event.instigator = Some(owner);
        event.magnitude = magnitude;
        cx.world.send_event(owner, event);
    }

    fn hurt(&self, cx: &mut AbilityCx<'_>) {
        let (owner, level) = (cx.entity(), cx.level());
        let _ = cx.world.apply(owner, Some(owner), &self.rules.hurt, level);
    }
}

impl Ability for Twin {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        let cue = self.rules.cue;
        cx.add_cue(cue);
        cx.execute_cue(cue);
        loop {
            let found = cx.cues().find(|held| held.1.tag == cue).map(|held| held.0);
            match found {
                Some(handle) if cx.remove_cue(handle) => {}
                _ => break,
            }
        }
        Self::send(cx, self.rules.strike, 1.0);
        self.hurt(cx);
        let held = cx.world.tags(cx.entity());
        if held.is_some_and(|counts| counts.count(self.rules.braced) > 0) {
            return Flow::Returned;
        }
        self.wait(cx, 0)
    }

    fn resume(&self, cx: &mut AbilityCx<'_>, wake: Wake) -> Flow {
        let Some((task, step)) = self.armed.get().filter(|held| held.0 == wake.task) else {
            return Flow::Waiting;
        };
        match wake.outcome {
            Outcome::Cancelled(_) => Flow::Waiting,
            Outcome::Progress => {
                self.hurt(cx);
                self.armed.set(Some((task, step)));
                Flow::Waiting
            }
            Outcome::Succeeded if step == 0 => {
                let flow = self.wait(cx, 1);
                Self::send(cx, self.rules.ask, 0.0);
                flow
            }
            Outcome::Succeeded if step < 7 => self.wait(cx, step + 1),
            Outcome::Succeeded => {
                self.armed.set(None);
                cx.end(false);
                Flow::Waiting
            }
        }
    }
}

/// The ability, with its rules found in `world`.
pub fn drill(
    world: &World,
    health: AttributeId,
    hurt: Rc<EffectDefinition>,
) -> Option<AbilityDefinition> {
    let tag = |name: &str| world.table().find(name);
    let braced = tag("State.Braced")?;
    let mut tagged = EffectQuery::default();
    tagged.asset_tags = TagQuery::new(TagQueryExpression {
        operator: Operator::AnyOf,
        tags: vec![braced],
        expressions: Vec::new(),
    });
    let rules = Rules {
        cue: tag("Cue.Guard")?,
        strike: tag("Event.Strike")?,
        braced,
        ask: tag("Cooldown.Slash")?,
        health,
        hurt,
        tagged: Rc::new(tagged),
        every: Rc::new(EffectQuery::default()),
    };
    Some(AbilityDefinition::new(Rc::new(move || {
        let made: Box<dyn Ability> = Box::new(Twin {
            rules: rules.clone(),
            armed: Cell::new(None),
        });
        Some(made)
    })))
}
