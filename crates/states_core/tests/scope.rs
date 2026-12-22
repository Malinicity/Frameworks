//! What the active levels hold in the game, and when it is given up.
#![cfg(feature = "gas")]

use gas_core::effects::{Component, DurationPolicy, EffectDefinition};
use gas_core::identity::EntityId;
use gas_core::tags::{TagDeclarations, TagId, TagNotice, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{EntitySetup, Limits, Listener, Notice, ScopeSet, World, WorldConfig};
use snapshot::{Reader, SnapshotError, Writer};
use states_core::{
    Finished, GasScope, GasTree, GasWorld, Instance, Level, Move, Persist, Priority, RestoreError,
    ScopeError, Selection, StartError, Status, TickError, Tree,
};
use std::cell::RefCell;
use std::error::Error;
use std::rc::Rc;

type Outcome = Result<(), Box<dyn Error>>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    Alive,
    Idle,
    Stunned,
    Dead,
    Gone,
}

const IDLE: [State; 2] = [State::Alive, State::Idle];
const STUNNED: [State; 2] = [State::Alive, State::Stunned];
const DEAD: [State; 1] = [State::Dead];
const GONE: [State; 1] = [State::Gone];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Event {
    Stun,
    Calm,
    Die,
    Vanish,
}

#[derive(Clone, Copy)]
struct Tags {
    alive: TagId,
    held: TagId,
    stunned: TagId,
}

struct Game {
    world: World,
    owner: EntityId,
}

impl GasWorld for Game {
    fn gas(&mut self) -> Option<(&mut World, EntityId)> {
        Some((&mut self.world, self.owner))
    }
}

/// Alive holds one tag, Idle and Stunned share another, Stunned adds an effect
/// and Dead asks for more effects than the entity has room for.
struct Body {
    alive: ScopeSet,
    idle: ScopeSet,
    stunned: ScopeSet,
    dead: ScopeSet,
}

fn granting(tag: TagId) -> Rc<EffectDefinition> {
    let mut definition = EffectDefinition::new(DurationPolicy::Infinite);
    definition.components.push(Component::TargetTags(vec![tag]));
    Rc::new(definition)
}

impl Body {
    fn new(tags: Tags) -> Self {
        let set = |tags: &[TagId], effects: Vec<Rc<EffectDefinition>>| ScopeSet {
            tags: tags.to_vec(),
            effects,
        };
        Self {
            alive: set(&[tags.alive], Vec::new()),
            idle: set(&[tags.held], Vec::new()),
            stunned: set(&[tags.held], vec![granting(tags.stunned)]),
            dead: set(&[], vec![granting(tags.stunned), granting(tags.alive)]),
        }
    }
}

impl Tree for Body {
    type State = State;
    type Event = Event;
    type Failure = ();
    type Memory = ();
    type World<'w> = Game;

    fn start(&self, select: &mut Selection<'_, Self>, _: &Game) -> Option<Move<State>> {
        select.go(&IDLE, 1)
    }

    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Self>,
        _: &(),
        _: &Game,
    ) -> Option<Move<State>> {
        if priority != Priority::Normal {
            return None;
        }
        let chosen = match select.event()? {
            Event::Stun => select.go(&STUNNED, 1),
            Event::Calm => select.go(&IDLE, 1),
            Event::Die => select.go(&DEAD, 0),
            Event::Vanish => select.go(&GONE, 0),
        };
        chosen.map(Move::by_event)
    }

    fn tasks(&self, state: State) -> usize {
        usize::from(state == State::Gone)
    }

    fn tick(&self, state: State, level: &mut Level<'_, ()>, _: &mut (), _: &mut Game) {
        if state == State::Gone {
            level.required(0, || Status::Succeeded);
        }
    }
}

impl GasTree for Body {
    fn scope(&self, state: State) -> Option<&ScopeSet> {
        match state {
            State::Alive => Some(&self.alive),
            State::Idle => Some(&self.idle),
            State::Stunned => Some(&self.stunned),
            State::Dead => Some(&self.dead),
            State::Gone => None,
        }
    }
}

struct Half;

impl RandomSource for Half {
    fn randf(&mut self) -> f32 {
        0.5
    }
}

#[derive(Default)]
struct Heard(RefCell<Vec<Notice>>);

impl Listener for Heard {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        self.0.borrow_mut().push(notice.clone());
    }
}

impl Heard {
    fn removed(&self, tag: TagId) -> usize {
        let gone = |notice: &&Notice| matches!(notice, Notice::Tag(TagNotice::Removed(gone)) if *gone == tag);
        self.0.borrow().iter().filter(gone).count()
    }
}

struct Rig {
    game: Game,
    tags: Tags,
    heard: Rc<Heard>,
}

fn spawn(world: &mut World) -> Result<EntityId, &'static str> {
    world
        .spawn(&EntitySetup::default())
        .map_err(|_| "no entity")
}

fn rig() -> Result<Rig, Box<dyn Error>> {
    let mut table = TagTable::build(&TagDeclarations::default()).map_err(|_| "no tags")?;
    let tags = Tags {
        alive: table.intern("State.Alive").map_err(|_| "no tags")?,
        held: table.intern("State.Held").map_err(|_| "no tags")?,
        stunned: table.intern("State.Stunned").map_err(|_| "no tags")?,
    };
    let mut world = World::new(WorldConfig {
        limits: Limits {
            effects: 1,
            ..Limits::default()
        },
        table,
        random: Box::new(Half),
    })
    .map_err(|_| "no world")?;
    let owner = spawn(&mut world)?;
    let heard = Rc::new(Heard::default());
    world.listen(owner, heard.clone()).ok_or("no listener")?;
    Ok(Rig {
        game: Game { world, owner },
        tags,
        heard,
    })
}

impl Rig {
    fn count(&self, tag: TagId) -> u32 {
        let held = self.game.world.tags(self.game.owner);
        held.map_or(0, |held| held.count_exact(tag))
    }

    /// How many holds there are of the alive, held and stunned tags.
    fn held(&self) -> [u32; 3] {
        let tags = self.tags;
        [tags.alive, tags.held, tags.stunned].map(|tag| self.count(tag))
    }

    fn body(&self) -> Instance<Body, GasScope> {
        Instance::with_scope(Body::new(self.tags), (), 1, GasScope::default())
    }
}

#[test]
fn the_active_levels_hold_their_scopes_until_stopped() -> Outcome {
    let mut rig = rig()?;
    let mut body = rig.body();
    body.start(&mut rig.game)?;
    assert_eq!(rig.held(), [1, 1, 0]);
    assert_eq!(body.stop(&mut rig.game).kept, None);
    assert_eq!(rig.held(), [0, 0, 0]);
    assert_eq!(body.stop(&mut rig.game).kept, None);
    assert_eq!(rig.heard.removed(rig.tags.held), 1);
    Ok(())
}

#[test]
fn a_transition_keeps_what_the_shared_levels_hold() -> Outcome {
    let mut rig = rig()?;
    let mut body = rig.body();
    body.start(&mut rig.game)?;
    body.post(Event::Stun)?;
    body.tick(0.0, &mut rig.game)?;
    assert_eq!(body.active(), STUNNED);
    assert_eq!(rig.held(), [1, 1, 1]);
    assert_eq!(rig.heard.removed(rig.tags.alive), 0);
    assert_eq!(rig.heard.removed(rig.tags.held), 0);
    body.post(Event::Calm)?;
    body.tick(0.0, &mut rig.game)?;
    assert_eq!(rig.held(), [1, 1, 0]);
    Ok(())
}

#[test]
fn a_refused_scope_keeps_the_path_and_the_event() -> Outcome {
    let mut rig = rig()?;
    let mut body = rig.body();
    body.start(&mut rig.game)?;
    rig.heard.0.borrow_mut().clear();
    body.post(Event::Die)?;
    let result = body.tick(0.5, &mut rig.game);
    assert_eq!(result, Err(TickError::Scope(ScopeError::Full)));
    assert_eq!(body.active(), IDLE);
    assert_eq!(rig.held(), [1, 1, 0]);
    assert_eq!(rig.heard.0.borrow().len(), 0);
    let stopped = body.stop(&mut rig.game);
    assert!(stopped.events.eq([Event::Die]));
    Ok(())
}

#[test]
fn a_refused_first_scope_leaves_the_instance_stopped() -> Outcome {
    let mut rig = rig()?;
    let elsewhere = rig.game.owner;
    rig.game
        .world
        .dispose(elsewhere)
        .map_err(|_| "not disposed")?;
    let mut body = rig.body();
    let result = body.start(&mut rig.game);
    assert_eq!(result, Err(StartError::Scope(ScopeError::Gone)));
    assert!(body.active().is_empty());
    Ok(())
}

#[test]
fn two_owners_hold_their_own() -> Outcome {
    let mut rig = rig()?;
    let first = rig.game.owner;
    let second = spawn(&mut rig.game.world)?;
    let (mut one, mut other) = (rig.body(), rig.body());
    one.start(&mut rig.game)?;
    rig.game.owner = second;
    other.start(&mut rig.game)?;
    // The wrong entity cannot give up what the first one holds.
    let stopped = one.stop(&mut rig.game);
    assert_eq!(stopped.kept, Some(ScopeError::Foreign));
    assert_eq!(rig.count(rig.tags.held), 1);
    other.stop(&mut rig.game);
    assert_eq!(rig.count(rig.tags.held), 0);
    rig.game.owner = first;
    assert_eq!(rig.count(rig.tags.held), 1);
    // The next run gives up what was kept before it takes anything.
    one.start(&mut rig.game)?;
    assert_eq!(rig.held(), [1, 1, 0]);
    Ok(())
}

#[test]
fn a_hold_made_before_a_reset_is_not_given_up_again() -> Outcome {
    let mut rig = rig()?;
    let mut body = rig.body();
    body.start(&mut rig.game)?;
    let owner = rig.game.owner;
    rig.game.world.reset(owner).map_err(|_| "not reset")?;
    rig.game.world.add_tag(owner, rig.tags.held);
    body.post(Event::Stun)?;
    body.tick(0.0, &mut rig.game)?;
    assert_eq!(rig.held(), [0, 2, 1]);
    body.stop(&mut rig.game);
    assert_eq!(rig.held(), [0, 1, 0]);
    Ok(())
}

#[test]
fn a_tree_that_ends_gives_up_its_scopes() -> Outcome {
    let mut rig = rig()?;
    let mut body = rig.body();
    body.start(&mut rig.game)?;
    body.post(Event::Vanish)?;
    body.tick(0.0, &mut rig.game)?;
    assert_eq!(rig.held(), [0, 0, 0]);
    let report = body.tick(0.0, &mut rig.game)?;
    assert_eq!(report.finished, Some(Finished::Succeeded));
    assert_eq!(report.kept, None);
    Ok(())
}

#[test]
fn warmed_scoped_transitions_do_not_allocate() -> Outcome {
    let mut rig = rig()?;
    let owner = rig.game.owner;
    // A listener that records allocates; the measure is of the change alone.
    let quiet = spawn(&mut rig.game.world)?;
    rig.game.owner = quiet;
    assert_ne!(owner, quiet);
    let mut body = rig.body();
    body.start(&mut rig.game)?;
    let round = |body: &mut Instance<Body, GasScope>, game: &mut Game| {
        let mut ran = true;
        for event in [Event::Stun, Event::Calm, Event::Die] {
            ran &= body.post(event).is_ok();
            let result = body.tick(0.01, game);
            ran &= result.is_ok() || result == Err(TickError::Scope(ScopeError::Full));
        }
        // The refused event stays queued: drop it with the run.
        ran &= body.stop(game).kept.is_none();
        ran && body.start(game).is_ok()
    };
    for _ in 0..2 {
        assert!(round(&mut body, &mut rig.game));
    }
    let mut ran = true;
    let used = allocation_counter::measure(|| {
        for _ in 0..16 {
            ran &= round(&mut body, &mut rig.game);
        }
    });
    assert!(ran);
    assert_eq!(used.count_total, 0);
    Ok(())
}

const PATHS: [&[State]; 4] = [&IDLE, &STUNNED, &DEAD, &GONE];

impl Persist for Body {
    fn identity(&self) -> (u64, u64) {
        (0x626f_6479, 1)
    }
    const EVENT_BYTES: usize = 1;
    const FAILURE_BYTES: usize = 0;
    const MEMORY_BYTES: usize = 0;

    fn state_id(&self, state: State) -> u16 {
        match state {
            State::Alive => 1,
            State::Idle => 2,
            State::Stunned => 3,
            State::Dead => 4,
            State::Gone => 5,
        }
    }

    fn path(&self, leaf: u16) -> Option<&'static [State]> {
        let found = |path: &&[State]| path.last().is_some_and(|last| self.state_id(*last) == leaf);
        PATHS.into_iter().find(found)
    }

    fn write_event(&self, _: Event, out: &mut Writer) {
        out.u8(0);
    }

    fn read_event(&self, from: &mut Reader<'_>) -> Result<Event, SnapshotError> {
        from.u8()?;
        Ok(Event::Stun)
    }

    fn write_failure(&self, (): (), _: &mut Writer) {}

    fn read_failure(&self, _: &mut Reader<'_>) -> Result<(), SnapshotError> {
        Ok(())
    }

    fn write_memory(&self, (): &(), _: &mut Writer) {}

    fn read_memory(&self, _: &mut Reader<'_>) -> Result<(), SnapshotError> {
        Ok(())
    }
}

#[test]
fn saving_leaves_the_scopes_and_restoring_holds_them_once() -> Outcome {
    let mut rig = rig()?;
    let first = rig.game.owner;
    let mut live = rig.body();
    live.start(&mut rig.game)?;
    live.post(Event::Stun)?;
    live.tick(0.0, &mut rig.game)?;
    rig.heard.0.borrow_mut().clear();
    let record = live.save()?;
    assert_eq!(rig.heard.0.borrow().len(), 0);
    assert_eq!(rig.held(), [1, 1, 1]);

    // A fresh actor and a fresh instance.
    rig.game.owner = spawn(&mut rig.game.world)?;
    let mut back = rig.body();
    back.restore(&record, &mut rig.game)?;
    assert_eq!(back.active(), STUNNED);
    assert_eq!(rig.held(), [1, 1, 1]);
    back.stop(&mut rig.game);
    assert_eq!(rig.held(), [0, 0, 0]);
    rig.game.owner = first;
    assert_eq!(rig.held(), [1, 1, 1]);
    Ok(())
}

#[test]
fn restoring_over_a_running_tree_grants_nothing_twice() -> Outcome {
    let mut rig = rig()?;
    let mut live = rig.body();
    live.start(&mut rig.game)?;
    live.post(Event::Stun)?;
    live.tick(0.0, &mut rig.game)?;
    let record = live.save()?;
    live.post(Event::Calm)?;
    live.tick(0.0, &mut rig.game)?;
    rig.heard.0.borrow_mut().clear();
    live.restore(&record, &mut rig.game)?;
    assert_eq!(rig.held(), [1, 1, 1]);
    assert_eq!(rig.heard.removed(rig.tags.alive), 0);
    assert_eq!(rig.heard.removed(rig.tags.held), 0);
    live.stop(&mut rig.game);
    assert_eq!(rig.held(), [0, 0, 0]);
    Ok(())
}

#[test]
fn a_refused_restore_keeps_the_live_tree() -> Outcome {
    let mut rig = rig()?;
    let mut live = rig.body();
    live.start(&mut rig.game)?;
    live.post(Event::Stun)?;
    live.tick(0.0, &mut rig.game)?;
    let stunned = live.save()?;
    live.post(Event::Calm)?;
    live.tick(0.0, &mut rig.game)?;
    let first = rig.game.owner;
    rig.game.owner = spawn(&mut rig.game.world)?;
    let result = live.restore(&stunned, &mut rig.game).map(|_| ());
    assert_eq!(result, Err(RestoreError::Scope(ScopeError::Foreign)));
    assert_eq!(live.active(), IDLE);
    rig.game.owner = first;
    assert_eq!(rig.held(), [1, 1, 0]);
    Ok(())
}
