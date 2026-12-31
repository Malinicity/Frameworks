//! A task that aimed an ability waits for its run: the end, the cancel, a run
//! over as it starts, a state left and a restore.

#![cfg(feature = "gas")]

use gas_core::identity::{AbilityHandle, ActivationId, EntityId};
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationContext, EntitySetup, Flow, GrantOptions,
    Limits, World, WorldConfig,
};
use states_core::{CastAt, Casts, Runs, StateId};
use std::error::Error;
use std::rc::Rc;

type Outcome = Result<(), Box<dyn Error>>;

struct Quiet;

impl RandomSource for Quiet {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

#[derive(Clone, Copy)]
enum Kind {
    /// Goes on until somebody ends it, and can be cancelled.
    Held,
    /// Goes on and takes no cancel.
    Stubborn,
    /// Over as it starts.
    Instant,
    /// Cancels itself as it starts.
    Fizzle,
}

struct Spell(Kind);

impl Ability for Spell {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        match self.0 {
            Kind::Instant => Flow::Returned,
            Kind::Fizzle => {
                cx.end(true);
                Flow::Waiting
            }
            _ => Flow::Waiting,
        }
    }

    fn can_be_cancelled(&self) -> bool {
        !matches!(self.0, Kind::Stubborn)
    }
}

struct Rig {
    world: World,
    owner: EntityId,
    casts: Rc<Casts>,
}

fn at(wait: u32) -> CastAt {
    CastAt {
        wait,
        state: StateId(1),
        task: 0,
    }
}

impl Rig {
    fn new() -> Result<Self, Box<dyn Error>> {
        let table = TagTable::build(&TagDeclarations::default()).map_err(|_| "the table")?;
        let mut world = World::new(WorldConfig {
            limits: Limits::default(),
            table,
            random: Box::new(Quiet),
        })
        .map_err(|_| "the world")?;
        let owner = world.spawn(&EntitySetup::default()).map_err(|_| "spawn")?;
        let casts = Rc::new(Casts::default());
        assert!(casts.attach(&mut world, owner));
        Ok(Self {
            world,
            owner,
            casts,
        })
    }

    fn grant(&mut self, kind: Kind) -> Result<AbilityHandle, Box<dyn Error>> {
        let definition = Rc::new(AbilityDefinition::new(Rc::new(move || {
            Some(Box::new(Spell(kind)) as Box<dyn Ability>)
        })));
        let options = GrantOptions::default();
        let granted = self.world.grant(self.owner, &definition, options);
        Ok(granted.map_err(|_| "grant")?)
    }

    fn begin(&mut self, wait: u32, handle: AbilityHandle) -> Option<bool> {
        self.casts
            .begin(&mut self.world, at(wait), handle, |world| {
                world
                    .try_activate(handle, ActivationContext::default())
                    .ok()
            })
    }

    fn ended(&self) -> Vec<(u32, bool)> {
        let ended = self.casts.ended();
        ended.map(|(place, ok)| (place.wait, ok)).collect()
    }

    fn going(&self, handle: AbilityHandle) -> Vec<ActivationId> {
        let rows = self.world.activation_scopes(handle);
        rows.map(|row| row.activation).collect()
    }

    fn cancel(&mut self, runs: Runs) {
        for (handle, run) in runs.into_iter().flatten() {
            self.world.cancel_run(handle, run);
        }
    }
}

#[test]
fn a_wait_ends_as_its_run_does() -> Outcome {
    let mut rig = Rig::new()?;
    let held = rig.grant(Kind::Held)?;
    assert_eq!(rig.begin(1, held), None, "it goes on");
    assert_eq!(rig.ended(), []);
    assert!(!rig.casts.owed());
    rig.world.end_ability(held, true);
    assert!(rig.casts.owed(), "a save now would lose how it went");
    assert_eq!(rig.ended(), [(1, true)]);
    assert!(rig.casts.is_empty());

    assert_eq!(rig.begin(2, held), None);
    rig.world.end_ability(held, false);
    assert_eq!(rig.ended(), [(2, false)]);

    // Refused: it runs already.
    assert_eq!(rig.begin(3, held), None);
    assert_eq!(rig.begin(4, held), Some(false));

    let instant = rig.grant(Kind::Instant)?;
    assert_eq!(rig.begin(5, instant), Some(true));
    let fizzle = rig.grant(Kind::Fizzle)?;
    assert_eq!(rig.begin(6, fizzle), Some(false));
    Ok(())
}

#[test]
fn a_wait_that_is_left_cancels_its_run_if_it_can() -> Outcome {
    let mut rig = Rig::new()?;
    let held = rig.grant(Kind::Held)?;
    let stubborn = rig.grant(Kind::Stubborn)?;
    assert_eq!(rig.begin(1, held), None);
    assert_eq!(rig.begin(2, stubborn), None);
    let kept = rig.casts.leave(|_| true);
    assert_eq!(kept.into_iter().flatten().count(), 0);

    let left = rig.casts.leave(|_| false);
    rig.cancel(left);
    assert!(rig.casts.is_empty());
    assert_eq!(rig.going(held), []);
    assert_eq!(rig.going(stubborn).len(), 1, "it takes no cancel");
    assert_eq!(rig.ended(), [], "nobody waits for it");
    Ok(())
}

#[test]
fn a_restored_wait_takes_up_the_run_that_came_back() -> Outcome {
    let mut rig = Rig::new()?;
    let held = rig.grant(Kind::Held)?;
    let other = rig.grant(Kind::Held)?;
    assert_eq!(rig.begin(1, held), None);
    assert_eq!(rig.begin(2, other), None);
    let going = rig.going(held);

    // The restored run waits for the first only.
    let left = rig.casts.restored([(at(7), held)].into_iter());
    rig.cancel(left);
    assert_eq!(rig.going(held), going, "not cast again");
    assert_eq!(rig.going(other), [], "nobody waits for it now");
    rig.casts.adopt(&rig.world);
    assert_eq!(rig.ended(), []);
    rig.world.end_ability(held, true);
    assert_eq!(rig.ended(), [(7, true)]);

    // One whose run did not come back has failed.
    let none = rig.casts.restored([(at(8), held)].into_iter());
    assert_eq!(none.into_iter().flatten().count(), 0);
    rig.casts.adopt(&rig.world);
    assert_eq!(rig.ended(), [(8, false)]);

    // One that ended before it was looked for is still heard.
    assert_eq!(rig.begin(9, held), None);
    let _ = rig.casts.restored([(at(10), held)].into_iter());
    rig.world.end_ability(held, true);
    rig.casts.adopt(&rig.world);
    assert_eq!(rig.ended(), [(10, true)]);
    Ok(())
}

#[test]
fn a_warmed_cast_allocates_nothing() -> Outcome {
    let mut rig = Rig::new()?;
    let held = rig.grant(Kind::Held)?;
    let round = |rig: &mut Rig, wait: u32| {
        let started = rig.begin(wait, held);
        rig.world.end_ability(held, true);
        let ended = rig.casts.ended().count();
        let started_again = rig.begin(wait + 1, held);
        let left = rig.casts.leave(|_| false);
        rig.cancel(left);
        (started, ended, started_again)
    };
    for wait in 0..8 {
        assert_eq!(round(&mut rig, wait), (None, 1, None));
    }
    let mut last = None;
    let counted = allocation_counter::measure(|| {
        for wait in 0..16 {
            last = Some(round(&mut rig, wait));
        }
    });
    assert_eq!(last, Some((None, 1, None)));
    assert_eq!(counted.count_total, 0);
    Ok(())
}
