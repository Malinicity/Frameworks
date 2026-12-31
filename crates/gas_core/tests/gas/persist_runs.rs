//! Running abilities and their waits written to a record and resumed on another entity.

use crate::abilities::{Script, Step, ability};
use crate::attributes::fixture::{ATTACK, DEFENSE, HEALTH, MANA, MAX_HEALTH, MAX_MANA};
use crate::world::fixture::{Fail, Heard, Outcome, Rig, any_of, infinite, lasting, rig, spawn};
use gas_core::effects::{AbilityGrant, Component, EffectDefinition, GrantRemoval};
use gas_core::identity::{AbilityHandle, ActivationId, EntityId, TaskId};
use gas_core::library::Library;
use gas_core::magnitudes::Scalable;
use gas_core::signals::{EventData, TargetData};
use gas_core::tags::TagId;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationContext, ActivationPolicy, Command,
    CommandStatus, CommitStatus, Cost, CostMode, CuePhase, DeliveryOrder, Derived, EventTrigger,
    Flow, GrantOptions, InstancingPolicy, Listener, Notice, Outcome as Woke, Payload, RestoreError,
    SaveError, TriggerSource, Wait, WaitProgress, Wake, World,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn named<T, E>(made: Result<T, E>) -> Result<T, Fail> {
    made.map_err(|_| Fail::Missing)
}

/// What the runs of the channel did, whatever entity they ran on.
#[derive(Default)]
struct Trace {
    activations: Cell<u32>,
    /// The entity and the repetition of each tick.
    ticks: RefCell<Vec<(EntityId, u32)>>,
    /// The entity and whether its run was cancelled.
    ends: RefCell<Vec<(EntityId, bool)>>,
    aims: RefCell<Vec<EntityId>>,
    /// What `restored` found: the answer to a commit, the event and the cues of the run.
    found: RefCell<Vec<(CommitStatus, Option<f64>, usize)>>,
    stubborn: Cell<bool>,
    refuses: Cell<bool>,
    /// Whether `restored` tells something of its own.
    loud: Cell<bool>,
}

const WAITS: usize = 3;
/// One wait in the state of a run: whether it goes on, its time and its count.
const ENTRY: usize = 13;

fn wait(at: usize) -> Wait {
    match at {
        0 => Wait::Repeat {
            interval: 0.5,
            times: 6,
        },
        1 => Wait::Delay(5.0),
        _ => Wait::TargetData,
    }
}

/// Ticks six times, ends after five seconds, takes an aim and glows while it runs.
struct Channel {
    trace: Rc<Trace>,
    cue: TagId,
    waits: [Cell<Option<TaskId>>; WAITS],
    loaded: RefCell<Vec<Option<WaitProgress>>>,
}

fn read(entry: &[u8]) -> Option<Option<WaitProgress>> {
    let elapsed = f64::from_le_bytes(entry.get(1..9)?.try_into().ok()?);
    let count = u32::from_le_bytes(entry.get(9..ENTRY)?.try_into().ok()?);
    Some((*entry.first()? == 1).then_some(WaitProgress { elapsed, count }))
}

impl Ability for Channel {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        self.trace.activations.set(self.trace.activations.get() + 1);
        cx.commit();
        if self.trace.stubborn.get() {
            cx.set_cancelable(false);
        }
        for (at, held) in self.waits.iter().enumerate() {
            held.set(cx.wait(wait(at)).ok());
        }
        cx.add_cue(self.cue);
        Flow::Waiting
    }

    fn resume(&self, cx: &mut AbilityCx<'_>, wake: Wake) -> Flow {
        let of = |at: usize| self.waits.get(at).and_then(Cell::get) == Some(wake.task);
        match wake.payload {
            Payload::Repeated(repetition) => {
                let tick = (cx.entity(), repetition);
                self.trace.ticks.borrow_mut().push(tick);
            }
            Payload::Target(_) => self.trace.aims.borrow_mut().push(cx.entity()),
            _ if of(1) && wake.outcome == Woke::Succeeded => return Flow::Returned,
            _ => {}
        }
        Flow::Waiting
    }

    fn ended(&self, cx: &mut AbilityCx<'_>, cancelled: bool) {
        self.trace.ends.borrow_mut().push((cx.entity(), cancelled));
    }

    fn save_run(&self, world: &World) -> Option<Vec<u8>> {
        let mut state = Vec::new();
        for held in &self.waits {
            let progress = held.get().and_then(|task| world.wait_progress(task));
            state.push(u8::from(progress.is_some()));
            let (elapsed, count) = progress.map_or((0.0, 0), |held| (held.elapsed, held.count));
            state.extend(elapsed.to_le_bytes());
            state.extend(count.to_le_bytes());
        }
        Some(state)
    }

    fn load_run(&self, state: &[u8]) -> bool {
        let entries: Option<Vec<_>> = state.chunks(ENTRY).map(read).collect();
        match entries {
            Some(entries) if !self.trace.refuses.get() && entries.len() == WAITS => {
                *self.loaded.borrow_mut() = entries;
                true
            }
            _ => false,
        }
    }

    fn restored(&self, cx: &mut AbilityCx<'_>) {
        let magnitude = cx.event().map(|event| event.magnitude);
        let cues = cx.cues().count();
        let paid = cx.commit().status;
        self.trace.found.borrow_mut().push((paid, magnitude, cues));
        let loaded = self.loaded.borrow().clone();
        for (at, (held, progress)) in self.waits.iter().zip(loaded).enumerate() {
            held.set(progress.and_then(|progress| cx.resume_wait(wait(at), progress).ok()));
        }
        if self.trace.loud.get() {
            cx.add_cue(self.cue);
        }
    }
}

pub(crate) struct Game {
    pub(crate) rig: Rig,
    pub(crate) library: Library,
    trace: Rc<Trace>,
}

pub(crate) fn game(adjust: impl FnOnce(&mut AbilityDefinition, &Rig)) -> Result<Game, Fail> {
    game_named("Aura", adjust)
}

/// The same game with the effect that grants the ability under another name.
pub(crate) fn game_named(
    effect: &str,
    adjust: impl FnOnce(&mut AbilityDefinition, &Rig),
) -> Result<Game, Fail> {
    let mut rig = rig()?;
    let mut library = Library::default();
    let attributes = [
        ("Health", HEALTH),
        ("MaxHealth", MAX_HEALTH),
        ("Attack", ATTACK),
        ("Defense", DEFENSE),
        ("Mana", MANA),
        ("MaxMana", MAX_MANA),
    ];
    for (name, id) in attributes {
        named(library.attribute(name, id))?;
    }
    let trace = Rc::new(Trace::default());
    let (held, cue) = (Rc::clone(&trace), rig.tags.burning);
    let mut channel = AbilityDefinition::new(Rc::new(move || {
        Some(Box::new(Channel {
            trace: Rc::clone(&held),
            cue,
            waits: Default::default(),
            loaded: RefCell::default(),
        }) as Box<dyn Ability>)
    }));
    channel.name = "Channel".into();
    channel.ability_tags = vec![rig.tags.burning];
    channel.activation_owned_tags = vec![rig.tags.stunned];
    channel.costs = vec![Cost {
        mode: CostMode::Absolute,
        target: MANA,
        reference: None,
        amount: Scalable::flat(10.0),
    }];
    let mut cooldown: EffectDefinition = lasting(Vec::new(), 8.0);
    cooldown.components = vec![Component::TargetTags(vec![rig.tags.marked])];
    channel.cooldown_effect = Some(Rc::new(cooldown));
    adjust(&mut channel, &rig);
    let id = named(library.ability("Channel", channel))?;
    let mut aura = infinite(Vec::new());
    aura.components = vec![Component::GrantAbilities(vec![AbilityGrant {
        ability: id,
        level: None,
        input: None,
        removal: GrantRemoval::CancelAndRemove,
    }])];
    named(library.effect(effect, aura))?;
    library.publish(&mut rig.world);
    Ok(Game {
        rig,
        library,
        trace,
    })
}

impl Game {
    pub(crate) fn give(&mut self) -> Result<AbilityHandle, Fail> {
        let channel = Rc::clone(self.library.find_ability("Channel").ok_or(Fail::Missing)?);
        let options = GrantOptions::default();
        named(self.rig.world.grant(self.rig.actor, &channel, options))
    }

    pub(crate) fn start(&mut self, handle: AbilityHandle) -> Result<ActivationId, Fail> {
        let mut event = EventData::new(self.rig.tags.marked);
        event.instigator = Some(self.rig.actor);
        event.magnitude = 3.0;
        let context = ActivationContext::from_event(event);
        named(self.rig.world.try_activate(handle, context))
    }

    pub(crate) fn save(&self, entity: EntityId) -> Result<Vec<u8>, SaveError> {
        let (catalog, derived) = (self.library.catalog(), Derived::default());
        self.rig.world.save(entity, catalog, &derived)
    }

    /// Another entity that takes `saved`, and what it says while it does.
    fn resume(&mut self, saved: &[u8]) -> Result<(EntityId, Rc<Heard>), Fail> {
        let other = spawn(&mut self.rig.world)?;
        let heard = Rc::new(Heard::default());
        let listening = self.rig.world.listen(other, heard.clone());
        listening.ok_or(Fail::Missing)?;
        let catalog = self.library.catalog();
        assert_eq!(
            self.rig.world.restore(other, catalog, saved),
            Ok(Vec::new())
        );
        Ok((other, heard))
    }

    fn handle(&self, entity: EntityId) -> Result<AbilityHandle, Fail> {
        self.rig.world.abilities(entity).next().ok_or(Fail::Missing)
    }

    pub(crate) fn running(&self, entity: EntityId) -> u32 {
        self.rig
            .world
            .abilities(entity)
            .filter_map(|handle| self.rig.world.ability(handle))
            .map(|held| held.active_count)
            .sum()
    }

    pub(crate) fn owned(&self, entity: EntityId) -> u32 {
        let tags = self.rig.world.tags(entity);
        tags.map_or(0, |held| held.count_exact(self.rig.tags.stunned))
    }

    fn mana(&self, entity: EntityId) -> Option<f64> {
        self.rig.world.attributes(entity)?.current(MANA)
    }

    fn ticks(&self, entity: EntityId) -> Vec<u32> {
        let ticks = self.trace.ticks.borrow();
        let ours = ticks.iter().filter(|tick| tick.0 == entity);
        ours.map(|tick| tick.1).collect()
    }

    pub(crate) fn ends(&self, entity: EntityId) -> Vec<bool> {
        let ends = self.trace.ends.borrow();
        let ours = ends.iter().filter(|end| end.0 == entity);
        ours.map(|end| end.1).collect()
    }
}

fn cues(heard: &Heard, wanted: CuePhase) -> usize {
    heard.count(|notice| matches!(notice, Notice::DirectCue { phase, .. } if *phase == wanted))
}

#[test]
fn a_resumed_run_pays_nothing_again_and_finishes_on_schedule() -> Outcome {
    let mut game = game(|_, _| {})?;
    game.trace.stubborn.set(true);
    let actor = game.rig.actor;
    let handle = game.give()?;
    game.start(handle)?;
    game.rig.world.advance(actor, 1.2, None);
    let saved = named(game.save(actor))?;
    let (other, heard) = game.resume(&saved)?;
    assert_eq!(game.trace.activations.get(), 1);
    let found = game.trace.found.borrow().clone();
    assert_eq!(found, [(CommitStatus::AlreadyCommitted, Some(3.0), 1)]);
    assert_eq!(game.mana(other), Some(40.0));
    assert_eq!(game.rig.world.effects(other).len(), 1);
    assert_eq!((game.running(other), game.owned(other)), (1, 1));
    assert_eq!(cues(&heard, CuePhase::Add), 1);
    let started = heard.count(|notice| matches!(notice, Notice::AbilityActivated { .. }));
    assert_eq!(started, 0);
    let burning = any_of(game.rig.tags.burning);
    game.rig
        .world
        .cancel_abilities_matching(other, &burning, None);
    assert_eq!(game.running(other), 1);
    assert_eq!(named(game.save(other))?, saved);
    for step in [0.4, 0.9, 0.5, 1.5, 1.0] {
        game.rig.world.advance(actor, step, None);
        game.rig.world.advance(other, step, None);
        let since: Vec<_> = game.ticks(actor).into_iter().skip(2).collect();
        assert_eq!(game.ticks(other), since);
        assert_eq!(game.ends(other), game.ends(actor));
    }
    assert_eq!(game.ticks(other), [2, 3, 4, 5]);
    assert_eq!(game.ends(other), [false]);
    assert_eq!((game.running(other), game.owned(other)), (0, 0));
    assert_eq!(cues(&heard, CuePhase::Add), 1);
    assert_eq!(cues(&heard, CuePhase::Remove), 1);
    Ok(())
}

#[test]
fn a_run_saved_again_after_a_restore_resumes_the_same() -> Outcome {
    let mut game = game(|_, _| {})?;
    let actor = game.rig.actor;
    let handle = game.give()?;
    game.start(handle)?;
    game.rig.world.advance(actor, 0.7, None);
    let saved = named(game.save(actor))?;
    let (other, _) = game.resume(&saved)?;
    game.rig.world.advance(other, 1.0, None);
    let again = named(game.save(other))?;
    let (third, _) = game.resume(&again)?;
    assert_eq!(named(game.save(third))?, again);
    game.rig.world.advance(third, 10.0, None);
    assert_eq!(game.ticks(third), [3, 4, 5]);
    assert_eq!(game.ends(third), [false]);
    assert_eq!(game.owned(third), 0);
    Ok(())
}

#[test]
fn queued_commands_that_name_a_saved_run_reach_it() -> Outcome {
    let mut game = game(|_, _| {})?;
    let actor = game.rig.actor;
    let handle = game.give()?;
    let activation = game.start(handle)?;
    let cancel = Command::Cancel { handle, activation };
    named(game.rig.world.enqueue_after(actor, 1.0, cancel))?;
    let aim = Command::TargetData {
        handle,
        activation,
        data: Rc::new(TargetData::new()),
    };
    let order = DeliveryOrder::ReadyFirst;
    assert!(game.rig.world.set_delivery_order(actor, order));
    named(game.rig.world.enqueue_after(actor, 0.5, aim))?;
    let saved = named(game.save(actor))?;
    let (other, heard) = game.resume(&saved)?;
    assert_eq!(named(game.save(other))?, saved);
    game.rig.world.advance(other, 0.6, None);
    assert_eq!(*game.trace.aims.borrow(), [other]);
    game.rig.world.advance(other, 0.5, None);
    assert_eq!(game.ends(other), [true]);
    let succeeded = heard.count(|notice| {
        matches!(notice, Notice::CommandSettled(record) if record.status == CommandStatus::Succeeded)
    });
    assert_eq!(succeeded, 2);
    Ok(())
}

/// Saves the entity the moment one of its abilities starts.
struct Autosave {
    library: Rc<Library>,
    told: RefCell<Vec<Result<(), SaveError>>>,
}

impl Listener for Autosave {
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice) {
        if matches!(notice, Notice::AbilityActivated { .. }) {
            let saved = world.save(entity, self.library.catalog(), &Derived::default());
            self.told.borrow_mut().push(saved.map(|_| ()));
        }
    }
}

#[test]
fn a_run_that_cannot_be_resumed_refuses_the_save_and_changes_nothing() -> Outcome {
    let mut game = game(|_, _| {})?;
    let actor = game.rig.actor;
    let handle = game.give()?;
    game.start(handle)?;
    let mut derived = Derived::default();
    derived.ability(handle);
    let catalog = game.library.catalog();
    let refused = game.rig.world.save(actor, catalog, &derived);
    assert_eq!(refused, Err(SaveError::NotResumable(handle)));
    assert_eq!((game.running(actor), game.owned(actor)), (1, 1));
    assert_eq!(game.ends(actor), [false; 0]);
    game.rig.world.end_ability(handle, true);

    let elsewhere = spawn(&mut game.rig.world)?;
    let mut event = EventData::new(game.rig.tags.marked);
    event.instigator = Some(elsewhere);
    game.rig.world.reset(actor).map_err(|_| Fail::Missing)?;
    let handle = game.give()?;
    let context = ActivationContext::from_event(event);
    named(game.rig.world.try_activate(handle, context))?;
    assert_eq!(game.save(actor), Err(SaveError::NotResumable(handle)));
    Ok(())
}

#[test]
fn a_behaviour_that_writes_no_state_refuses_the_save() -> Outcome {
    let script = Script::waiting();
    let mut game = game(|channel, _| channel.factory = ability(&script).factory)?;
    let actor = game.rig.actor;
    let handle = game.give()?;
    game.start(handle)?;
    assert_eq!(game.save(actor), Err(SaveError::NotResumable(handle)));
    assert_eq!(game.running(actor), 1);
    assert_eq!(script.told(Step::Ended(true)), 0);
    Ok(())
}

#[test]
fn a_save_in_the_middle_of_a_start_is_refused() -> Outcome {
    let mut game = game(|_, _| {})?;
    let actor = game.rig.actor;
    let autosave = Rc::new(Autosave {
        library: Rc::new(std::mem::take(&mut game.library)),
        told: RefCell::default(),
    });
    let listening = game.rig.world.listen(actor, autosave.clone());
    listening.ok_or(Fail::Missing)?;
    let channel = autosave.library.find_ability("Channel");
    let channel = Rc::clone(channel.ok_or(Fail::Missing)?);
    let options = GrantOptions::default();
    let handle = named(game.rig.world.grant(actor, &channel, options))?;
    game.start(handle)?;
    let told = autosave.told.borrow();
    assert_eq!(*told, [Err(SaveError::NotResumable(handle))]);
    Ok(())
}

#[test]
fn a_record_whose_state_is_not_taken_back_changes_nothing() -> Outcome {
    let mut game = game(|_, _| {})?;
    let actor = game.rig.actor;
    let handle = game.give()?;
    game.start(handle)?;
    let saved = named(game.save(actor))?;
    game.trace.refuses.set(true);
    let catalog = game.library.catalog();
    let refused = game.rig.world.restore(actor, catalog, &saved);
    assert_eq!(refused, Err(RestoreError::NotResumable));
    assert_eq!((game.running(actor), game.owned(actor)), (1, 1));
    assert_eq!(game.handle(actor)?, handle);
    assert_eq!(game.ends(actor), [false; 0]);
    assert_eq!(game.save(actor), Ok(saved));
    Ok(())
}

/// What a listener does, once, at the first cue a restore adds.
enum Meddling {
    Restore(Vec<u8>),
    Reset,
}

/// Meddles with a restore and asks for a save at everything it hears.
struct Meddler {
    library: Rc<Library>,
    once: RefCell<Option<Meddling>>,
    told: RefCell<Vec<Result<(), SaveError>>>,
}

impl Listener for Meddler {
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice) {
        let added = matches!(
            notice,
            Notice::DirectCue {
                phase: CuePhase::Add,
                ..
            }
        );
        let once = added.then(|| self.once.borrow_mut().take()).flatten();
        match once {
            Some(Meddling::Restore(record)) => {
                let restored = world.restore(entity, self.library.catalog(), &record);
                assert_eq!(restored, Err(RestoreError::Restoring));
            }
            Some(Meddling::Reset) => assert!(world.reset(entity).is_ok()),
            None => {}
        }
        let saved = world.save(entity, self.library.catalog(), &Derived::default());
        self.told.borrow_mut().push(saved.map(|_| ()));
    }
}

#[test]
fn a_save_is_refused_until_a_restore_is_over() -> Outcome {
    // Whether a listener restores again in the middle, and whether `restored` tells something.
    for (nested, loud) in [(false, false), (false, true), (true, false)] {
        let mut game = game(|_, _| {})?;
        let actor = game.rig.actor;
        let handle = game.give()?;
        let activation = game.start(handle)?;
        let cancel = Command::Cancel { handle, activation };
        named(game.rig.world.enqueue_after(actor, 1.0, cancel))?;
        let saved = named(game.save(actor))?;
        game.trace.loud.set(loud);
        let library = Rc::new(std::mem::take(&mut game.library));
        let meddler = Rc::new(Meddler {
            library: Rc::clone(&library),
            once: RefCell::new(nested.then(|| Meddling::Restore(saved.clone()))),
            told: RefCell::default(),
        });
        let other = spawn(&mut game.rig.world)?;
        let listening = game.rig.world.listen(other, meddler.clone());
        listening.ok_or(Fail::Missing)?;
        let catalog = library.catalog();
        assert_eq!(
            game.rig.world.restore(other, catalog, &saved),
            Ok(Vec::new())
        );
        let told = meddler.told.borrow().clone();
        assert!(told.contains(&Err(SaveError::Restoring)));
        let refused = |one: &Result<(), SaveError>| *one == Err(SaveError::Restoring);
        assert!(told.iter().all(refused), "{told:?}");
        let after = game.rig.world.save(other, catalog, &Derived::default());
        if loud {
            assert!(after.is_ok());
        } else {
            assert_eq!(after, Ok(saved));
        }
    }
    Ok(())
}

/// A reset takes with it the wait for judgement of a restore, even one made in the middle of it.
#[test]
fn a_passive_granted_after_a_reset_is_judged_at_once() -> Outcome {
    for during in [false, true] {
        let mut game = game(|channel, rig| {
            channel.activation_policy = ActivationPolicy::Passive;
            channel.activation_required = any_of(rig.tags.marked);
            channel.cooldown_effect = None;
        })?;
        let actor = game.rig.actor;
        let worn = game.rig.tags.marked;
        game.rig.world.add_tag(actor, worn);
        game.give()?;
        let saved = named(game.save(actor))?;
        let library = Rc::new(std::mem::take(&mut game.library));
        let meddler = Rc::new(Meddler {
            library: Rc::clone(&library),
            once: RefCell::new(during.then_some(Meddling::Reset)),
            told: RefCell::default(),
        });
        let other = spawn(&mut game.rig.world)?;
        let listening = game.rig.world.listen(other, meddler);
        listening.ok_or(Fail::Missing)?;
        let catalog = library.catalog();
        assert_eq!(
            game.rig.world.restore(other, catalog, &saved),
            Ok(Vec::new())
        );
        if !during {
            game.rig.world.reset(other).map_err(|_| Fail::Missing)?;
        }
        assert_eq!(game.running(other), 0);
        game.rig.world.add_tag(other, worn);
        let channel = library.find_ability("Channel");
        let channel = Rc::clone(channel.ok_or(Fail::Missing)?);
        let options = GrantOptions::default();
        named(game.rig.world.grant(other, &channel, options))?;
        assert_eq!(game.running(other), 1);
        game.rig.world.remove_tag(other, worn);
        assert_eq!(game.running(other), 0, "reset during the restore: {during}");
    }
    Ok(())
}

#[test]
fn a_restored_run_is_not_started_again_by_its_policy_or_its_tags() -> Outcome {
    for policy in [ActivationPolicy::OnGranted, ActivationPolicy::Passive] {
        let mut game = game(|channel, _| channel.activation_policy = policy)?;
        let actor = game.rig.actor;
        let script = Rc::new(Script::default());
        let mut echo = ability(&script);
        echo.triggers = vec![EventTrigger {
            source: TriggerSource::OwnedTagAdded,
            query: any_of(game.rig.tags.stunned),
        }];
        named(game.library.ability("Echo", echo))?;
        game.library.publish(&mut game.rig.world);
        let echo = Rc::clone(game.library.find_ability("Echo").ok_or(Fail::Missing)?);
        let options = GrantOptions::default();
        named(game.rig.world.grant(actor, &echo, options))?;
        game.give()?;
        assert_eq!(game.trace.activations.get(), 1);
        assert_eq!(script.told(Step::Activated), 1);
        let saved = named(game.save(actor))?;
        let (other, _) = game.resume(&saved)?;
        assert_eq!(game.trace.activations.get(), 1);
        assert_eq!(script.told(Step::Activated), 1);
        assert_eq!((game.running(other), game.owned(other)), (1, 1));
        assert_eq!(game.mana(other), Some(40.0));
    }
    Ok(())
}

/// A worn item brings the required tag only when its bag is restored, after the entity.
#[test]
fn a_restored_passive_is_judged_at_the_next_time_step() -> Outcome {
    // Whether the bag comes back, and whether the game steps by turns.
    for (brought, turns) in [(true, false), (false, false), (false, true)] {
        let mut game = game(|channel, rig| {
            channel.activation_policy = ActivationPolicy::Passive;
            channel.activation_required = any_of(rig.tags.marked);
            channel.cooldown_effect = None;
        })?;
        let actor = game.rig.actor;
        let worn = game.rig.tags.marked;
        game.rig.world.add_tag(actor, worn);
        game.give()?;
        assert_eq!(game.running(actor), 1);
        let mut derived = Derived::default();
        derived.tag(worn);
        let catalog = game.library.catalog();
        let saved = named(game.rig.world.save(actor, catalog, &derived))?;
        let (other, _) = game.resume(&saved)?;
        assert_eq!((game.running(other), game.owned(other)), (1, 1));
        // Another change comes first, as when the bag brings something else before the tag.
        game.rig.world.add_tag(other, game.rig.tags.burning);
        assert_eq!((game.running(other), game.ends(other)), (1, Vec::new()));
        if brought {
            game.rig.world.add_tag(other, worn);
        }
        if turns {
            game.rig.world.advance_turns(other, 1);
        } else {
            game.rig.world.advance(other, 0.1, None);
        }
        assert_eq!(game.running(other), u32::from(brought));
        // From then on it is judged as any other.
        if brought {
            game.rig.world.remove_tag(other, worn);
        }
        assert_eq!((game.running(other), game.ends(other)), (0, vec![true]));
    }
    Ok(())
}

/// The bag brings the tag back after the entity: that is not the tag arriving anew.
#[test]
fn a_tag_that_comes_back_after_a_load_starts_no_second_run() -> Outcome {
    for source in [TriggerSource::OwnedTagAdded, TriggerSource::OwnedTagPresent] {
        let mut game = game(|channel, rig| {
            channel.instancing_policy = InstancingPolicy::PerExecution;
            channel.cooldown_effect = None;
            channel.triggers = vec![EventTrigger {
                source,
                query: any_of(rig.tags.marked),
            }];
        })?;
        let actor = game.rig.actor;
        let worn = game.rig.tags.marked;
        game.give()?;
        game.rig.world.add_tag(actor, worn);
        assert_eq!(game.running(actor), 1);
        let mut derived = Derived::default();
        derived.tag(worn);
        let catalog = game.library.catalog();
        let saved = named(game.rig.world.save(actor, catalog, &derived))?;
        let (other, _) = game.resume(&saved)?;
        game.rig.world.add_tag(other, worn);
        assert_eq!((game.running(other), game.trace.activations.get()), (1, 1));
        assert_eq!(game.mana(other), Some(40.0));
        // A later removal and return of the tag does what it always did.
        game.rig.world.remove_tag(other, worn);
        game.rig.world.add_tag(other, worn);
        let kept = u32::from(source == TriggerSource::OwnedTagAdded);
        assert_eq!(game.running(other), 1 + kept);
        assert_eq!(game.trace.activations.get(), 2);

        // A tag that has not come back by the next time step is new when it does.
        let (late, _) = game.resume(&saved)?;
        game.rig.world.advance(late, 0.1, None);
        game.rig.world.add_tag(late, worn);
        assert_eq!(game.running(late), 2);
        assert_eq!(game.trace.activations.get(), 3);
    }
    Ok(())
}

#[test]
fn every_run_of_an_ability_comes_back() -> Outcome {
    let mut game = game(|channel, _| {
        channel.instancing_policy = InstancingPolicy::PerExecution;
        channel.cooldown_effect = None;
    })?;
    let actor = game.rig.actor;
    let handle = game.give()?;
    game.start(handle)?;
    game.rig.world.advance(actor, 0.7, None);
    game.start(handle)?;
    let saved = named(game.save(actor))?;
    let (other, heard) = game.resume(&saved)?;
    assert_eq!((game.running(other), game.owned(other)), (2, 1));
    assert_eq!(cues(&heard, CuePhase::Add), 2);
    assert_eq!(game.mana(other), Some(30.0));
    assert_eq!(named(game.save(other))?, saved);
    game.rig.world.advance(other, 4.4, None);
    assert_eq!((game.running(other), game.owned(other)), (1, 1));
    game.rig.world.advance(other, 0.7, None);
    assert_eq!((game.running(other), game.owned(other)), (0, 0));
    assert_eq!(cues(&heard, CuePhase::Remove), 2);
    Ok(())
}

#[test]
fn a_run_of_an_ability_an_effect_grants_comes_back() -> Outcome {
    let mut game = game(|_, _| {})?;
    let actor = game.rig.actor;
    let aura = Rc::clone(game.library.find_effect("Aura").ok_or(Fail::Missing)?);
    let applied = game.rig.world.apply(actor, None, &aura, 1.0);
    applied.handle.ok_or(Fail::Missing)?;
    let handle = game.handle(actor)?;
    game.start(handle)?;
    let saved = named(game.save(actor))?;
    let (other, heard) = game.resume(&saved)?;
    assert_eq!((game.running(other), game.owned(other)), (1, 1));
    assert_eq!(cues(&heard, CuePhase::Add), 1);
    assert_eq!(game.trace.activations.get(), 1);
    assert_eq!(named(game.save(other))?, saved);
    Ok(())
}
