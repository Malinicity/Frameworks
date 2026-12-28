//! What a listener keeps of what it was told goes on reading what it was told, however the
//! world reuses the rest.

use super::Unbuilt;
use super::dispatch::scene;
use super::effects::hit;
use gas_core::effects::EffectSpec;
use gas_core::identity::EntityId;
use gas_core::signals::{CueParams, EventData, Place, TargetData, TargetHit};
use gas_core::tags::TagId;
use gas_core::targeting::TargetReport;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationContext, Flow, GrantOptions, GroupMode,
    Listener, Notice, Payload, Wait, Wake, World,
};
use std::cell::RefCell;
use std::rc::Rc;

/// Keeps what it was told, in room made before.
#[derive(Default)]
struct Keeper {
    events: RefCell<Vec<Rc<EventData>>>,
    cues: RefCell<Vec<Rc<CueParams>>>,
    specs: RefCell<Vec<Rc<EffectSpec>>>,
}

impl Listener for Keeper {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        match notice {
            Notice::GameplayEvent(event) => self.events.borrow_mut().push(Rc::clone(event)),
            Notice::DirectCue { params, .. } => self.cues.borrow_mut().push(Rc::clone(params)),
            Notice::Received { spec, .. } | Notice::AppliedToTarget { spec, .. } => {
                self.specs.borrow_mut().push(Rc::clone(spec));
            }
            _ => {}
        }
    }
}

/// What a listener keeps of an event, a cue or an application stays as it was told, however
/// many of them follow.
#[test]
fn what_a_listener_keeps_is_never_written_again() -> Result<(), Unbuilt> {
    const MANY: u32 = 1_200;
    let (mut world, actor, other, names) = scene()?;
    let kept = Rc::new(Keeper::default());
    world.listen(actor, kept.clone());
    let hit = hit();
    for turn in 0..MANY {
        let mut event = EventData::new(names.strike);
        event.instigator = Some(other);
        event.magnitude = f64::from(turn);
        world.send_event(actor, event);
        let mut params = CueParams::new(names.cue);
        params.magnitude = f64::from(turn);
        params.source_tags = vec![names.mark];
        world.execute_cue(actor, params);
        world.apply(actor, Some(other), &hit, f64::from(turn));
    }
    let numbered = |turn: usize| u32::try_from(turn).map(f64::from).ok();
    let events = kept.events.borrow();
    assert_eq!(events.len(), MANY as usize);
    for (turn, event) in events.iter().enumerate() {
        assert_eq!(Some(event.magnitude), numbered(turn));
        assert_eq!(event.instigator_tags.as_deref(), Some(&[names.mark][..]));
        assert_eq!(event.target_tags.as_deref(), Some(&[names.mark][..]));
    }
    let cues = kept.cues.borrow();
    assert_eq!(cues.len(), MANY as usize);
    for (turn, params) in cues.iter().enumerate() {
        assert_eq!(Some(params.magnitude), numbered(turn));
        assert_eq!(params.source_tags, [names.mark]);
    }
    let specs = kept.specs.borrow();
    assert_eq!(specs.len(), MANY as usize);
    for (turn, spec) in specs.iter().enumerate() {
        assert_eq!(Some(spec.level), numbered(turn));
        assert_eq!(spec.source_tags(), [names.mark]);
    }
    Ok(())
}

/// The hits each application of an aim was told stay as they were told, however many aims
/// follow.
#[test]
fn what_a_listener_keeps_of_an_aim_is_never_written_again() -> Result<(), Unbuilt> {
    const MANY: u16 = 40;
    let (mut world, actor, other, _) = scene()?;
    let kept = Rc::new(Keeper::default());
    world.listen(actor, kept.clone());
    let spec = world.make_spec(Some(actor), &hit(), 1.0);
    let mut report = TargetReport::default();
    for turn in 0..MANY {
        let mut aim = TargetData::new();
        aim.push(TargetHit::on(other).at(Place::Space {
            position: [f32::from(turn), 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
        }));
        world.apply_to_targets(actor, &spec, &aim, &mut report);
        assert_eq!(report.applied_count(), 1);
    }
    let specs = kept.specs.borrow();
    let told: Vec<_> = specs
        .iter()
        .filter_map(|spec| spec.aimed.as_ref()?.hits().first()?.place)
        .map(|place| place.position()[0])
        .collect();
    assert!(
        told.iter().copied().eq((0..MANY).map(f32::from)),
        "{told:?}"
    );
    Ok(())
}

/// A value nobody gave is not left over from the event before it.
#[test]
fn an_event_without_tags_of_its_own_carries_none_of_an_earlier_one() -> Result<(), Unbuilt> {
    let (mut world, actor, other, names) = scene()?;
    let mut tagged = EventData::new(names.strike);
    tagged.instigator = Some(other);
    world.send_event(actor, tagged);
    let kept = Rc::new(Keeper::default());
    for _ in 0..3 {
        world.send_event(actor, EventData::new(names.strike));
    }
    world.listen(actor, kept.clone());
    world.send_event(actor, EventData::new(names.strike));
    let events = kept.events.borrow();
    let last = events.last().ok_or(Unbuilt::World)?;
    assert_eq!(last.instigator_tags, None);
    assert_eq!(last.target_tags.as_deref(), Some(&[names.mark][..]));
    Ok(())
}

/// A context made in the room of a kept event says what `ActivationContext::from_event` says,
/// and whoever keeps it goes on reading it however many follow.
#[test]
fn a_kept_context_is_never_written_again() -> Result<(), Unbuilt> {
    let (mut world, actor, other, names) = scene()?;
    let event = |magnitude: f64| {
        let mut event = EventData::new(names.strike);
        event.instigator = Some(other);
        event.target = Some(actor);
        event.magnitude = magnitude;
        event
    };
    let kept = world.context_from_event(event(1.0));
    for turn in 2..1_200_u32 {
        drop(world.context_from_event(event(f64::from(turn))));
    }
    let told = kept.event.as_deref().map(|event| {
        let tags = (event.instigator_tags.clone(), event.target_tags.clone());
        (event.magnitude, event.instigator, tags)
    });
    assert_eq!(told, Some((1.0, Some(other), (None, None))));
    assert!(kept.effect.is_none());
    Ok(())
}

/// Waits for a strike or a long delay, and keeps what the winner saw.
struct Winning {
    strike: TagId,
    seen: Rc<RefCell<Vec<Rc<Payload>>>>,
}

impl Ability for Winning {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        let strike = cx.wait(Wait::Event {
            tag: self.strike,
            once: true,
            exact: false,
            from: None,
        });
        let delay = cx.wait(Wait::Delay(60.0));
        let (Ok(strike), Ok(delay)) = (strike, delay) else {
            return Flow::Returned;
        };
        // A group that is refused would leave no run to end.
        let _ = cx.group(GroupMode::Any, &[strike, delay]);
        Flow::Waiting
    }

    fn resume(&self, _: &mut AbilityCx<'_>, wake: Wake) -> Flow {
        if let Payload::Winner { payload, .. } = wake.payload {
            self.seen.borrow_mut().push(payload);
        }
        Flow::Returned
    }
}

/// What an ability keeps of the winner of a group stays as it was told, however many groups
/// follow.
#[test]
fn what_an_ability_keeps_of_a_winner_is_never_written_again() -> Result<(), Unbuilt> {
    const MANY: u32 = 40;
    let (mut world, actor, _, names) = scene()?;
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (strike, keeps) = (names.strike, Rc::clone(&seen));
    let definition = Rc::new(AbilityDefinition::new(Rc::new(move || {
        let seen = Rc::clone(&keeps);
        Some(Box::new(Winning { strike, seen }) as Box<dyn Ability>)
    })));
    let handle = world
        .grant(actor, &definition, GrantOptions::default())
        .map_err(|_| Unbuilt::World)?;
    for turn in 0..MANY {
        let started = world.try_activate(handle, ActivationContext::default());
        assert!(started.is_ok());
        let mut event = EventData::new(names.strike);
        event.magnitude = f64::from(turn);
        world.send_event(actor, event);
    }
    let magnitudes: Vec<_> = seen
        .borrow()
        .iter()
        .filter_map(|payload| match payload.as_ref() {
            Payload::Event(event) => Some(event.magnitude),
            _ => None,
        })
        .collect();
    assert!(
        magnitudes.iter().copied().eq((0..MANY).map(f64::from)),
        "{magnitudes:?}"
    );
    Ok(())
}
