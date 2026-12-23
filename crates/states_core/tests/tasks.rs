//! What the tasks of a level do to it.

mod support;

use states_core::{Finished, Instance, Level, Move, Priority, Selection, Status, TickError, Tree};
use support::{Event, Guard, Memory, RECOVER, World};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// One state with two task slots: the first fails, the second counts its runs.
struct Pair {
    required: bool,
    declared: usize,
}

const ONLY: [u8; 1] = [0];

impl Tree for Pair {
    type State = u8;
    type Event = ();
    type Failure = ();
    type Memory = u32;
    type World<'w> = ();

    fn start(&self, select: &mut Selection<'_, Self>, _: &()) -> Option<Move<u8>> {
        select.go(&ONLY, 0)
    }

    fn transition(
        &self,
        _: Priority,
        _: &mut Selection<'_, Self>,
        _: &u32,
        _: &(),
    ) -> Option<Move<u8>> {
        None
    }

    fn tasks(&self, _: u8) -> usize {
        self.declared
    }

    fn tick(&self, _: u8, level: &mut Level<'_, ()>, runs: &mut u32, _: &mut ()) {
        if self.required {
            level.required(0, || Status::Failed(()));
        } else {
            level.optional(0, || Status::Failed(()));
        }
        level.required(1, || {
            *runs += 1;
            Status::Running
        });
    }
}

fn pair(required: bool, declared: usize) -> Instance<Pair> {
    Instance::new(Pair { required, declared }, 0, 0)
}

#[test]
fn a_required_failure_skips_the_tasks_after_it() -> Outcome {
    let mut instance = pair(true, 2);
    instance.start(&mut ())?;
    instance.tick(0.0, &mut ())?;
    assert_eq!(*instance.memory(), 0);
    let report = instance.tick(0.0, &mut ())?;
    assert_eq!(report.finished, Some(Finished::Failed(())));
    Ok(())
}

#[test]
fn an_optional_failure_is_not_the_level_s() -> Outcome {
    let mut instance = pair(false, 2);
    instance.start(&mut ())?;
    instance.tick(0.0, &mut ())?;
    assert_eq!(instance.tick(0.0, &mut ())?.finished, None);
    assert_eq!(*instance.memory(), 2);
    Ok(())
}

#[test]
fn a_task_run_in_a_slot_nobody_declared_is_reported() -> Outcome {
    let mut instance = pair(false, 1);
    instance.start(&mut ())?;
    assert_eq!(instance.tick(0.0, &mut ()), Err(TickError::Tasks));
    Ok(())
}

#[test]
fn a_failure_rule_takes_a_failed_level_elsewhere() -> Outcome {
    let mut world = World::new();
    world.break_attack = true;
    world.recovers = true;
    let mut instance = Instance::new(Guard, Memory::default(), 7);
    instance.start(&mut world)?;
    instance.post(Event::Engage)?;
    instance.tick(0.0, &mut world)?;
    let report = instance.tick(0.0, &mut world)?;
    assert_eq!((report.transitions, report.finished), (1, None));
    assert_eq!(instance.active(), RECOVER);
    assert_eq!(instance.tick(0.0, &mut world)?.finished, None);
    Ok(())
}

#[test]
fn a_task_that_ends_is_named_once() -> Outcome {
    let mut instance = pair(false, 2);
    instance.start(&mut ())?;
    assert_eq!(instance.ended_tasks().count(), 0);
    instance.tick(0.0, &mut ())?;
    let ended: Vec<_> = instance.ended_tasks().collect();
    assert_eq!(ended, [(0, 0, Status::Failed(()))]);
    instance.tick(0.0, &mut ())?;
    assert_eq!(instance.ended_tasks().count(), 0);
    Ok(())
}

#[test]
fn cancelled_events_are_handed_back_once() -> Outcome {
    let mut instance = pair(false, 2);
    instance.start(&mut ())?;
    instance.post(()).map_err(|_| "not posted")?;
    assert_eq!(instance.cancel_events().count(), 1);
    assert_eq!(instance.stop(&mut ()).events.count(), 0);
    Ok(())
}
