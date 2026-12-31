//! The same abilities written in Rust against the core: what each graph says,
//! said with the calls a game in Rust makes.

use gas_core::effects::{Component, DurationPolicy, EffectDefinition, EffectQuery};
use gas_core::identity::EntityId;
use gas_core::library::Library;
use gas_core::magnitudes::Scalable;
use gas_core::signals::{CueParams, EventData};
use gas_core::tags::{Operator, TagId, TagQuery, TagQueryExpression};
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationPolicy, CommitStatus, Cost, CostMode, Edge,
    EventTrigger, Flow, InputKey, NetExecutionPolicy, Outcome, Payload, Removal, TriggerSource,
    Wait, Wake, World,
};
use std::cell::Cell;
use std::rc::Rc;

pub const NAMES: [&str; 11] = [
    "Strike", "Heal", "Rouse", "Sweep", "Charge", "Aura", "Welcome", "Pulse", "Sentry", "Rally",
    "Decree",
];

#[derive(Clone, Copy, PartialEq)]
enum Spell {
    Strike,
    Heal,
    Rouse,
    Sweep,
    Charge,
    Aura,
    Welcome,
    Pulse,
    Sentry,
    Rally,
    Decree,
}

const SPELLS: [Spell; 11] = [
    Spell::Strike,
    Spell::Heal,
    Spell::Rouse,
    Spell::Sweep,
    Spell::Charge,
    Spell::Aura,
    Spell::Welcome,
    Spell::Pulse,
    Spell::Sentry,
    Spell::Rally,
    Spell::Decree,
];

struct Coded {
    spell: Spell,
    library: Rc<Library>,
    /// Which wait of the run comes next.
    stage: Cell<u8>,
}

fn tag(world: &World, name: &str) -> Option<TagId> {
    world.table().find(name)
}

fn holds(world: &World, who: EntityId, name: &str) -> bool {
    let id = tag(world, name);
    let counts = world.tags(who);
    id.zip(counts)
        .is_some_and(|(id, counts)| counts.count(id) > 0)
}

fn commit(cx: &mut AbilityCx<'_>) -> bool {
    cx.is_current() && cx.commit().status == CommitStatus::Success && cx.is_current()
}

fn send(cx: &mut AbilityCx<'_>, who: EntityId, name: &str, magnitude: f64) {
    if let Some(id) = tag(cx.world, name) {
        let mut event = EventData::new(id);
        event.instigator = Some(cx.entity());
        event.magnitude = magnitude;
        cx.world.send_event(who, event);
    }
}

fn remove_cues(cx: &mut AbilityCx<'_>, name: &str) {
    let Some(id) = tag(cx.world, name) else {
        return;
    };
    loop {
        let found = cx.cues().find(|held| held.1.tag == id).map(|held| held.0);
        match found {
            Some(handle) if cx.remove_cue(handle) => {}
            _ => return,
        }
    }
}

impl Coded {
    fn apply(&self, cx: &mut AbilityCx<'_>, who: Option<EntityId>, effect: &str) -> bool {
        let definition = self.library.find_effect(effect).map(Rc::clone);
        let who = who.filter(|id| cx.world.contains(*id));
        let Some((definition, who)) = definition.zip(who) else {
            return false;
        };
        let (level, source) = (cx.level(), Some(cx.entity()));
        cx.world.apply(who, source, &definition, level).is_ok()
    }

    fn own(&self, cx: &mut AbilityCx<'_>, effect: &str) -> bool {
        let owner = cx.entity();
        self.apply(cx, Some(owner), effect)
    }

    fn cue_on(&self, cx: &mut AbilityCx<'_>, who: EntityId, name: &str) {
        if let Some(id) = tag(cx.world, name) {
            let by = Some(cx.world.effect_target(cx.entity()));
            let mut params = CueParams::for_target(id, by, Some(who), 4.0);
            params.location = Some([1.0, 2.0, 3.0]);
            params.normal = Some([0.0, 1.0, 0.0]);
            cx.world.execute_cue(who, params);
        }
    }

    /// Arm `wait` and remember where the run goes on.
    fn wait(&self, cx: &mut AbilityCx<'_>, stage: u8, wait: Wait) -> Flow {
        self.stage.set(stage);
        match cx.wait(wait) {
            Ok(_) => Flow::Waiting,
            Err(_) => Flow::Returned,
        }
    }

    fn delay(&self, cx: &mut AbilityCx<'_>, stage: u8, seconds: f64) -> Flow {
        self.wait(cx, stage, Wait::Delay(seconds))
    }

    /// Wait for a target and then ask for one.
    fn ask(&self, cx: &mut AbilityCx<'_>, stage: u8, request: &str) -> Flow {
        let Some(answer) = tag(cx.world, "Area.Hit") else {
            return Flow::Returned;
        };
        let wait = Wait::Event {
            tag: answer,
            once: true,
            exact: false,
            from: None,
        };
        let flow = self.wait(cx, stage, wait);
        if cx.is_current() {
            let owner = cx.entity();
            send(cx, owner, request, 0.0);
        }
        flow
    }

    fn strike(&self, cx: &mut AbilityCx<'_>, target: Option<EntityId>) {
        let target = target.filter(|id| cx.world.contains(*id));
        if target.is_some_and(|who| holds(cx.world, who, "State.Immune")) {
            cx.end(true);
            return;
        }
        if commit(cx)
            && self.apply(cx, target, "Hurt")
            && let Some(who) = target
        {
            self.cue_on(cx, who, "Cue.Hit");
        }
    }

    fn rouse(&self, cx: &mut AbilityCx<'_>, target: Option<EntityId>) {
        if self.own(cx, "Buff")
            && self.apply(cx, target, "Weaken")
            && let Some(who) = target
        {
            send(cx, who, "Event.Weakened", 2.0);
        }
    }

    fn sentry(&self, cx: &mut AbilityCx<'_>, wake: &Wake) -> Flow {
        let stage = self.stage.get();
        if stage == 6 {
            let yes = matches!(wake.payload, Payload::Confirmed(true));
            self.own(cx, if yes { "Hurt" } else { "Mend" });
            return Flow::Returned;
        }
        if !self.own(cx, "Regen") {
            return Flow::Returned;
        }
        let input = |edge| Wait::Input {
            input: InputKey::Own,
            edge,
        };
        let next = match stage {
            1 => Wait::EffectApplied {
                query: Some(Rc::new(EffectQuery::default())),
                on: None,
                periodic: false,
                once: true,
            },
            2 => Wait::EffectRemoved {
                which: Removal::Matching(Rc::new(EffectQuery::default())),
                on: None,
            },
            3 => input(Edge::Pressed),
            4 => input(Edge::Released),
            _ => Wait::ConfirmCancel {
                confirm: None,
                cancel: None,
            },
        };
        self.wait(cx, stage + 1, next)
    }
}

impl Ability for Coded {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        let target = cx.event().and_then(|event| event.target);
        match self.spell {
            Spell::Strike => self.strike(cx, target),
            Spell::Heal => {
                if commit(cx) && self.own(cx, "Mend") {
                    if let Some(id) = tag(cx.world, "Cue.Hit") {
                        cx.execute_cue(id);
                    }
                }
            }
            Spell::Rouse => self.rouse(cx, target),
            Spell::Sweep => return self.ask(cx, 1, "Area.Seek"),
            Spell::Charge => {
                if commit(cx) {
                    if let Some(id) = tag(cx.world, "Cue.Aura") {
                        cx.add_cue(id);
                    }
                    return self.delay(cx, 1, 0.3);
                }
            }
            Spell::Aura => {
                let every = Wait::Repeat {
                    interval: 0.2,
                    times: 0,
                };
                return self.wait(cx, 1, every);
            }
            Spell::Welcome => {
                self.own(cx, "Mend");
            }
            Spell::Pulse => {
                if commit(cx) {
                    self.own(cx, "Daze");
                }
            }
            Spell::Sentry => {
                return match tag(cx.world, "State.Marked") {
                    Some(id) => self.wait(cx, 1, Wait::TagAdded { tag: id, on: None }),
                    None => Flow::Returned,
                };
            }
            Spell::Rally => {
                if commit(cx) && self.own(cx, "Hurt") {
                    return self.delay(cx, 1, 0.2);
                }
            }
            Spell::Decree => {
                self.own(cx, "Hurt");
            }
        }
        Flow::Returned
    }

    fn resume(&self, cx: &mut AbilityCx<'_>, wake: Wake) -> Flow {
        if matches!(wake.outcome, Outcome::Cancelled(_)) {
            return Flow::Waiting;
        }
        match self.spell {
            Spell::Sweep => {
                let Payload::Event(event) = &wake.payload else {
                    return Flow::Returned;
                };
                if event.magnitude > 0.5 && self.apply(cx, event.target, "Hurt") {
                    return self.ask(cx, 2, "Area.Next");
                }
                Flow::Returned
            }
            Spell::Charge if self.stage.get() == 1 => {
                if !self.own(cx, "Hurt") {
                    return Flow::Returned;
                }
                remove_cues(cx, "Cue.Aura");
                self.delay(cx, 2, 0.3)
            }
            Spell::Charge => {
                if let Some(id) = tag(cx.world, "Cue.Aura") {
                    cx.add_cue(id);
                }
                self.own(cx, "Mend");
                Flow::Returned
            }
            Spell::Aura => {
                self.own(cx, "Regen");
                Flow::Waiting
            }
            Spell::Sentry => self.sentry(cx, &wake),
            Spell::Rally => {
                self.own(cx, "Mend");
                Flow::Returned
            }
            _ => Flow::Returned,
        }
    }
}

fn triggered(tag: TagId) -> EventTrigger {
    EventTrigger {
        source: TriggerSource::GameplayEvent,
        query: TagQuery::new(TagQueryExpression {
            operator: Operator::AnyOf,
            tags: vec![tag],
            expressions: Vec::new(),
        }),
    }
}

/// What a row of the table of abilities says, written as a definition.
fn definition(
    spell: Spell,
    name: &str,
    library: &Rc<Library>,
    world: &World,
) -> Option<AbilityDefinition> {
    let held = Rc::clone(library);
    let mut made = AbilityDefinition::new(Rc::new(move || {
        let coded = Coded {
            spell,
            library: Rc::clone(&held),
            stage: Cell::new(0),
        };
        Some(Box::new(coded) as Box<dyn Ability>)
    }));
    made.name = name.to_owned();
    let cost = match spell {
        Spell::Strike => Some(10.0),
        Spell::Heal => Some(5.0),
        Spell::Charge => Some(1.0),
        _ => None,
    };
    if let Some(amount) = cost {
        made.costs = vec![Cost {
            mode: CostMode::Absolute,
            target: library.attribute_id("Mana")?,
            reference: None,
            amount: Scalable::flat(amount),
        }];
    }
    made.requires_event_target = matches!(spell, Spell::Strike | Spell::Rouse);
    match spell {
        Spell::Strike => {
            made.activation_policy = ActivationPolicy::OnGameplayEvent;
            made.triggers = vec![triggered(tag(world, "Event.Strike")?)];
            let mut cooldown = EffectDefinition::new(DurationPolicy::Duration);
            cooldown.duration = 1.0;
            cooldown.components = vec![Component::TargetTags(vec![tag(world, "Cooldown.Strike")?])];
            made.cooldown_effect = Some(Rc::new(cooldown));
        }
        Spell::Pulse => {
            let mut cooldown = EffectDefinition::new(DurationPolicy::TurnBased);
            cooldown.turns = 2;
            cooldown.components = vec![Component::TargetTags(vec![tag(world, "Cooldown.Pulse")?])];
            made.cooldown_effect = Some(Rc::new(cooldown));
        }
        Spell::Aura => made.activation_policy = ActivationPolicy::Passive,
        Spell::Welcome => made.activation_policy = ActivationPolicy::OnGranted,
        Spell::Rally => made.net_execution_policy = NetExecutionPolicy::LocalPredicted,
        Spell::Decree => made.net_execution_policy = NetExecutionPolicy::ServerOnly,
        _ => {}
    }
    // A network names a definition by its identity, which only the library
    // gives: the two halves of a pair share it, each with its own behaviour.
    made.id = library.find_ability(name).and_then(|listed| listed.id);
    Some(made)
}

/// Every ability in Rust, by its name.
pub fn abilities(
    library: &Rc<Library>,
    world: &World,
) -> Vec<(&'static str, Rc<AbilityDefinition>)> {
    let each = SPELLS.into_iter().zip(NAMES);
    let made = each.filter_map(|(spell, name)| {
        let made = definition(spell, name, library, world)?;
        Some((name, Rc::new(made)))
    });
    made.collect()
}
