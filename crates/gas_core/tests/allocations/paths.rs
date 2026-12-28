//! What aimed applications, groups of waits, activations from an event and effects that grant
//! abilities ask of the allocator once their storage is warm.

use super::dispatch::{Names, scene};
use super::effects::hit;
use super::{Unbuilt, health};
use allocation_counter::measure;
use gas_core::effects::{
    AbilityGrant, Component, DurationPolicy, EffectDefinition, EffectSpec, GrantRemoval,
};
use gas_core::identity::{AbilityHandle, DefinitionId, EntityId};
use gas_core::signals::{EventData, TargetData, TargetHit};
use gas_core::targeting::TargetReport;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationContext, EntitySetup, Flow, GroupMode, Wait,
    Wake, World,
};
use std::rc::Rc;

/// Waits for the next strike and for a tenth of a second, as one.
struct Grouped {
    names: Names,
    mode: GroupMode,
}

impl Ability for Grouped {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        let strike = cx.wait(Wait::Event {
            tag: self.names.strike,
            once: true,
            exact: false,
            from: None,
        });
        let delay = cx.wait(Wait::Delay(0.1));
        let (Ok(strike), Ok(delay)) = (strike, delay) else {
            return Flow::Returned;
        };
        // A group that is refused would leave no run to end.
        let _ = cx.group(self.mode, &[strike, delay]);
        Flow::Waiting
    }

    fn resume(&self, _: &mut AbilityCx<'_>, _: Wake) -> Flow {
        Flow::Returned
    }
}

struct Once;

impl Ability for Once {
    fn is_stateless(&self) -> bool {
        true
    }

    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Returned
    }
}

fn once() -> AbilityDefinition {
    AbilityDefinition::new(Rc::new(|| Some(Box::new(Once) as Box<dyn Ability>)))
}

fn grouped(names: Names, mode: GroupMode) -> AbilityDefinition {
    AbilityDefinition::new(Rc::new(move || {
        Some(Box::new(Grouped { names, mode }) as Box<dyn Ability>)
    }))
}

/// Lasts, and grants an ability for as long as it does.
fn granting(granted: DefinitionId) -> Rc<EffectDefinition> {
    let mut made = EffectDefinition::new(DurationPolicy::Infinite);
    made.components = vec![Component::GrantAbilities(vec![AbilityGrant {
        ability: granted,
        level: None,
        input: None,
        removal: GrantRemoval::CancelAndRemove,
    }])];
    Rc::new(made)
}

struct Stage {
    world: World,
    actor: EntityId,
    other: EntityId,
    names: Names,
    aim: TargetData,
    report: TargetReport,
    spec: EffectSpec,
    hit: Rc<EffectDefinition>,
    granting: Rc<EffectDefinition>,
    all: AbilityHandle,
    any: AbilityHandle,
    once: AbilityHandle,
}

impl Stage {
    fn new() -> Result<Self, Unbuilt> {
        let (mut world, actor, other, names) = scene()?;
        let third = world
            .spawn(&EntitySetup {
                sets: vec![health().into()],
                ..EntitySetup::default()
            })
            .map_err(|_| Unbuilt::World)?;
        let mut aim = TargetData::new();
        aim.push(TargetHit::on(other));
        aim.push(TargetHit::on(third));
        let mut spec = world.make_spec(Some(actor), &hit(), 1.0);
        spec.dynamic_tags.push(names.cue);
        spec.passed_in_tags.push(names.mark);
        let mut give = |definition: AbilityDefinition| {
            world
                .grant(actor, &Rc::new(definition), Default::default())
                .map_err(|_| Unbuilt::World)
        };
        let all = give(grouped(names, GroupMode::All))?;
        let any = give(grouped(names, GroupMode::Any))?;
        let once_handle = give(once())?;
        let id = DefinitionId::new(7).ok_or(Unbuilt::World)?;
        let mut granted = once();
        granted.id = Some(id);
        world.define_ability(Rc::new(granted));
        Ok(Self {
            world,
            actor,
            other,
            names,
            aim,
            report: TargetReport::default(),
            spec,
            hit: hit(),
            granting: granting(id),
            all,
            any,
            once: once_handle,
        })
    }

    fn event(&self) -> EventData {
        let mut event = EventData::new(self.names.strike);
        event.instigator = Some(self.other);
        event
    }

    fn waited(&mut self, handle: AbilityHandle) {
        assert!(self.world.try_activate(handle, Default::default()).is_ok());
        let event = self.event();
        assert!(self.world.send_event(self.actor, event));
        self.world.advance(self.actor, 0.1, None);
        assert_eq!(self.world.activation_scopes(handle).count(), 0);
    }

    /// Every path once, each counted by itself after the first rounds.
    fn round(&mut self, counted: &mut [(&'static str, u64)], warm: bool) {
        let mut step = |at: usize, name: &'static str, work: &mut dyn FnMut()| {
            let used = measure(work);
            if let Some(held) = counted.get_mut(at) {
                held.0 = name;
                held.1 += if warm { used.count_total } else { 0 };
            }
        };
        step(0, "apply_to_targets", &mut || {
            self.world
                .apply_to_targets(self.actor, &self.spec, &self.aim, &mut self.report);
            assert_eq!(self.report.applied_count(), 2);
        });
        step(1, "aim_ability", &mut || {
            self.world
                .aim_ability(self.once, None, &self.hit, &self.aim, &mut self.report);
            assert_eq!(self.report.applied_count(), 2);
        });
        step(2, "wait_all", &mut || self.waited(self.all));
        step(3, "wait_any", &mut || self.waited(self.any));
        step(4, "activate_from_event", &mut || {
            let context = ActivationContext::from_event(self.event());
            assert!(self.world.try_activate(self.once, context).is_ok());
        });
        step(5, "grant_by_effect", &mut || {
            let held = self.world.abilities(self.actor).count();
            let applied = self.world.apply(self.actor, None, &self.granting, 1.0);
            assert_eq!(self.world.abilities(self.actor).count(), held + 1);
            let handle = applied.handle;
            assert!(handle.is_some_and(|held| self.world.remove_effect(held, None).is_ok()));
            assert_eq!(self.world.abilities(self.actor).count(), held);
        });
        step(6, "activate_from_kept_event", &mut || {
            let event = self.event();
            let context = self.world.context_from_event(event);
            assert!(self.world.try_activate(self.once, context).is_ok());
        });
    }
}

/// What each path asks for in one warmed round. Only `activate_from_event` asks: its
/// context is made by `ActivationContext::from_event`, which has no world to keep the event
/// in; `World::context_from_event` has, and asks for nothing.
const OWED: [(&str, u64); 7] = [
    ("apply_to_targets", 0),
    ("aim_ability", 0),
    ("wait_all", 0),
    ("wait_any", 0),
    ("activate_from_event", 1),
    ("grant_by_effect", 0),
    ("activate_from_kept_event", 0),
];

#[test]
fn warmed_aims_groups_contexts_and_grants_ask_for_nothing() -> Result<(), Unbuilt> {
    const WARMUP: usize = 8;
    const MEASURED: u64 = 16;
    let mut stage = Stage::new()?;
    let mut counted = [("", 0_u64); 7];
    for round in 0..WARMUP + 16 {
        stage.round(&mut counted, round >= WARMUP);
    }
    let owed = OWED.map(|(name, each)| (name, each * MEASURED));
    assert_eq!(counted, owed);
    Ok(())
}
