//! What events, cues, applications and activations ask of the allocator once their storage is
//! warm.

use super::effects::{cleanse, follows, hit, query, sounding, stacked, ticking_often, timed};
use super::{MARK, Unbuilt, ticking};
use allocation_counter::measure;
use gas_core::effects::{EffectDefinition, EffectQuery, EffectSpec};
use gas_core::identity::{AbilityHandle, AttributeId, EntityId};
use gas_core::signals::{CueParams, EventData};
use gas_core::tags::TagId;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationPolicy, EventTrigger, Flow, Listener, Notice,
    TriggerSource, Wait, Wake, World,
};
use std::cell::Cell;
use std::rc::Rc;

pub(super) const HEALTH: AttributeId = AttributeId::new(0);
const STRIKE: &str = "Event.Strike";
const HEARD: &str = "Event.Heard";
const CUE: &str = "Cue.Guard";

#[derive(Clone, Copy)]
pub(super) struct Names {
    pub(super) strike: TagId,
    pub(super) heard: TagId,
    pub(super) cue: TagId,
    pub(super) mark: TagId,
}

/// Hears everything and keeps nothing.
#[derive(Default)]
struct Deaf(Cell<u32>);

impl Listener for Deaf {
    fn notify(&self, _: &mut World, _: EntityId, _: &Notice) {
        self.0.set(self.0.get() + 1);
    }
}

/// A world whose two actors hold a tag, so that events and specs have tags to carry.
pub(super) fn scene() -> Result<(World, EntityId, EntityId, Names), Unbuilt> {
    let (mut world, actor) = ticking()?;
    let tag = |world: &World, name| world.table().find(name).ok_or(Unbuilt::Tags);
    let names = Names {
        strike: tag(&world, STRIKE)?,
        heard: tag(&world, HEARD)?,
        cue: tag(&world, CUE)?,
        mark: tag(&world, MARK)?,
    };
    world.add_tag(actor, names.mark);
    let other = world
        .spawn(&gas_core::world::EntitySetup {
            sets: vec![super::health().into()],
            tags: vec![names.mark],
            ..Default::default()
        })
        .map_err(|_| Unbuilt::World)?;
    Ok((world, actor, other, names))
}

/// Plays cues, says an event, hurts its owner and waits for events and effects.
struct Drill {
    names: Names,
    hurt: Rc<EffectDefinition>,
    wanted: Rc<EffectQuery>,
}

impl Ability for Drill {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        let (owner, cue) = (cx.entity(), self.names.cue);
        cx.add_cue(cue);
        cx.execute_cue(cue);
        let found = cx.cues().find(|held| held.1.tag == cue).map(|held| held.0);
        if let Some(found) = found {
            cx.remove_cue(found);
        }
        let mut event = EventData::new(self.names.heard);
        event.instigator = Some(owner);
        cx.world.send_event(owner, event);
        cx.world.apply(owner, Some(owner), &self.hurt, 1.0);
        let waits = [
            Wait::Repeat {
                interval: 0.1,
                times: 2,
            },
            Wait::Event {
                tag: self.names.strike,
                once: true,
                exact: false,
                from: None,
            },
            Wait::EffectApplied {
                query: Some(Rc::clone(&self.wanted)),
                on: None,
                periodic: false,
                once: true,
            },
        ];
        for wait in waits {
            // A refused wait would show as a run that never ends.
            let _ = cx.wait(wait);
        }
        Flow::Waiting
    }

    fn resume(&self, _: &mut AbilityCx<'_>, _: Wake) -> Flow {
        Flow::Waiting
    }
}

struct Once;

impl Ability for Once {
    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Returned
    }
}

fn drill(names: Names) -> AbilityDefinition {
    let hurt = hit();
    let wanted = Rc::new(EffectQuery {
        granted_tags: query(names.cue),
        ..EffectQuery::default()
    });
    AbilityDefinition::new(Rc::new(move || {
        let made: Box<dyn Ability> = Box::new(Drill {
            names,
            hurt: Rc::clone(&hurt),
            wanted: Rc::clone(&wanted),
        });
        Some(made)
    }))
}

/// Starts for every strike that is sent, and is over at once.
fn triggered(names: Names) -> AbilityDefinition {
    let mut made = AbilityDefinition::new(Rc::new(|| Some(Box::new(Once) as Box<dyn Ability>)));
    made.activation_policy = ActivationPolicy::OnGameplayEvent;
    made.triggers = vec![EventTrigger {
        source: TriggerSource::GameplayEvent,
        query: query(names.strike),
    }];
    made
}

struct Stage {
    world: World,
    actor: EntityId,
    other: EntityId,
    names: Names,
    hit: Rc<EffectDefinition>,
    held: Rc<EffectDefinition>,
    spec: EffectSpec,
    stacked: Rc<EffectDefinition>,
    cleanse: Rc<EffectDefinition>,
    drill: AbilityHandle,
    heard: Rc<Deaf>,
    /// A spec with a cue, and the value its cue is told in.
    sounding: EffectSpec,
    told: CueParams,
}

impl Stage {
    fn new() -> Result<Self, Unbuilt> {
        let (mut world, actor, other, names) = scene()?;
        let heard = Rc::new(Deaf::default());
        world.listen(actor, heard.clone());
        world.listen(other, heard.clone());
        let drill = world
            .grant(actor, &Rc::new(drill(names)), Default::default())
            .map_err(|_| Unbuilt::World)?;
        world
            .grant(actor, &Rc::new(triggered(names)), Default::default())
            .map_err(|_| Unbuilt::World)?;
        assert!(world.apply(actor, Some(other), &follows(), 1.0).is_ok());
        assert!(world.apply(other, None, &ticking_often(), 1.0).is_ok());
        let spec = world.make_spec(Some(other), &hit(), 1.0);
        let sounding = world.make_spec(Some(other), &sounding(names), 1.0);
        Ok(Self {
            world,
            actor,
            other,
            names,
            hit: hit(),
            held: timed(names),
            spec,
            stacked: stacked(),
            cleanse: cleanse(names),
            drill,
            heard,
            sounding,
            told: CueParams::new(names.cue),
        })
    }

    fn strike(&mut self) {
        let mut event = EventData::new(self.names.strike);
        event.instigator = Some(self.other);
        assert!(self.world.send_event(self.actor, event));
    }

    /// Every operation once, each counted by itself after the first rounds.
    fn round(&mut self, counted: &mut [(&'static str, u64)], frame: u64, warm: bool) {
        let mut step = |at: usize, name: &'static str, work: &mut dyn FnMut()| {
            let used = measure(work);
            if let Some(held) = counted.get_mut(at) {
                held.0 = name;
                held.1 += if warm { used.count_total } else { 0 };
            }
        };
        let (actor, other, cue) = (self.actor, self.other, self.names.cue);
        step(0, "send_event", &mut || self.strike());
        step(1, "execute_cue", &mut || {
            assert!(self.world.execute_cue(actor, CueParams::new(cue)));
        });
        step(2, "add_and_remove_cue", &mut || {
            let added = self.world.add_cue(actor, CueParams::new(cue));
            assert!(added.is_some_and(|added| self.world.remove_cue(actor, added)));
        });
        step(3, "apply_instant", &mut || {
            assert!(self.world.apply(actor, Some(other), &self.hit, 1.0).is_ok());
        });
        step(4, "apply_timed_and_remove", &mut || {
            let applied = self.world.apply(actor, Some(other), &self.held, 1.0);
            let handle = applied.handle;
            assert!(handle.is_some_and(|held| self.world.remove_effect(held, None).is_ok()));
        });
        step(5, "apply_spec", &mut || {
            assert!(self.world.apply_spec(actor, &mut self.spec).is_ok());
        });
        step(6, "apply_spec_to_target", &mut || {
            let sent = self
                .world
                .apply_spec_to_target(other, &mut self.spec, actor);
            assert!(sent.is_ok());
        });
        step(7, "apply_new_spec_to_target", &mut || {
            let mut spec = self.world.make_spec(Some(other), &self.hit, 1.0);
            let sent = self.world.apply_spec_to_target(other, &mut spec, actor);
            assert!(sent.is_ok());
        });
        step(8, "activate", &mut || {
            let started = self.world.try_activate(self.drill, Default::default());
            assert!(started.is_ok());
        });
        step(9, "repeat", &mut || {
            self.world.advance(actor, 0.1, None);
            self.world.advance(actor, 0.1, None);
        });
        step(10, "waits_answered", &mut || {
            self.strike();
            let applied = self.world.apply(actor, Some(other), &self.held, 1.0);
            let handle = applied.handle;
            assert!(handle.is_some_and(|held| self.world.remove_effect(held, None).is_ok()));
        });
        step(11, "end_with_waits", &mut || {
            self.world.end_ability(self.drill, true);
            assert!(
                self.world
                    .try_activate(self.drill, Default::default())
                    .is_ok()
            );
            self.world.end_ability(self.drill, true);
        });
        step(12, "stack", &mut || {
            assert!(
                self.world
                    .apply(other, Some(actor), &self.stacked, 1.0)
                    .is_ok()
            );
        });
        step(13, "cleanse", &mut || {
            assert!(
                self.world
                    .apply(actor, Some(other), &self.held, 1.0)
                    .is_ok()
            );
            assert!(
                self.world
                    .apply(actor, Some(other), &self.cleanse, 1.0)
                    .is_ok()
            );
            assert!(self.world.effects(actor).len() <= 2);
        });
        step(14, "follow", &mut || {
            assert!(self.world.apply(other, Some(actor), &self.hit, 1.0).is_ok());
        });
        step(15, "overdue", &mut || {
            self.world.advance(other, 1.0, Some(frame));
        });
        step(16, "fill_cue_params", &mut || {
            let told = &mut self.told;
            let filled = self
                .world
                .fill_cue_params(actor, &self.sounding, None, 0, told);
            assert!(filled && !told.target_tags.is_empty());
        });
    }
}

#[test]
fn warmed_dispatch_does_not_allocate() -> Result<(), Unbuilt> {
    let mut stage = Stage::new()?;
    let mut counted = [("", 0_u64); 17];
    for round in 0..24 {
        stage.round(&mut counted, round, round >= 8);
    }
    let asked: Vec<_> = counted.iter().filter(|held| held.1 != 0).collect();
    assert!(asked.is_empty(), "{asked:?}");
    assert!(stage.heard.0.get() > 24);
    Ok(())
}
