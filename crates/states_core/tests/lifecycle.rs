//! What an instance owns: its life, its time, its events, its tasks and its
//! limits.

mod support;

use allocation_counter::measure;
use states_core::{
    Finished, Instance, MAX_EVENTS, Move, PostError, Priority, Selection, StartError, TickError,
    Tree,
};
use support::{ATTACK, Event, Guard, IDLE, Memory, State, Step, World};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn guard(world: &mut World) -> Result<Instance<Guard>, Box<dyn std::error::Error>> {
    let mut instance = Instance::new(Guard, Memory::default(), 7);
    instance.start(world)?;
    Ok(instance)
}

#[test]
fn a_second_start_is_refused_and_stop_is_idempotent() -> Outcome {
    let mut world = World::new();
    let mut instance = guard(&mut world)?;
    assert_eq!(instance.start(&mut world), Err(StartError::Running));
    assert_eq!(instance.active(), IDLE);
    assert_eq!(instance.stop(&mut world).events.count(), 0);
    assert_eq!(instance.stop(&mut world).events.count(), 0);
    assert!(instance.active().is_empty());
    assert_eq!(instance.tick(0.0, &mut world), Err(TickError::Stopped));
    Ok(())
}

#[test]
fn stop_leaves_leaf_first_and_returns_the_events_not_examined() -> Outcome {
    let mut world = World::new();
    let mut instance = guard(&mut world)?;
    instance.post(Event::Engage)?;
    instance.post(Event::Noise)?;
    instance.tick(0.0, &mut world)?;
    world.trace.clear();
    let left: Vec<Event> = instance.stop(&mut world).events.collect();
    assert_eq!(left, [Event::Noise]);
    assert_eq!(
        world.trace,
        [
            Step::Exit(State::Attack),
            Step::Exit(State::Combat),
            Step::Exit(State::Alive),
        ]
    );
    assert_eq!(
        instance.post(Event::Hit),
        Err(PostError::Stopped(Event::Hit))
    );
    Ok(())
}

#[test]
fn an_invalid_delta_changes_nothing() -> Outcome {
    let mut world = World::new();
    let mut instance = guard(&mut world)?;
    instance.tick(1.0, &mut world)?;
    instance.post(Event::Engage)?;
    for delta in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(instance.tick(delta, &mut world), Err(TickError::Delta));
    }
    assert_eq!(instance.active(), IDLE);
    assert_eq!(instance.elapsed(0), Some(1.0));
    instance.tick(f64::MAX, &mut world)?;
    instance.tick(f64::MAX, &mut world)?;
    assert_eq!(instance.elapsed(0), Some(f64::MAX));
    Ok(())
}

#[test]
fn a_new_task_gets_no_time_and_a_finished_one_does_not_run_again() -> Outcome {
    let mut world = World::new();
    let mut instance = guard(&mut world)?;
    instance.post(Event::Engage)?;
    instance.tick(0.5, &mut world)?;
    assert_eq!(instance.memory().delta, 0.0);
    world.trace.clear();
    instance.tick(0.5, &mut world)?;
    assert_eq!(instance.memory().delta, 0.5);
    assert_eq!(world.trace, [Step::Swing]);
    // The attack succeeded: the next tick leaves it, and nothing swings again.
    instance.tick(0.5, &mut world)?;
    assert_eq!(instance.memory().swings, 2);
    Ok(())
}

#[test]
fn a_failure_with_no_handler_cleans_up_and_reports_why() -> Outcome {
    let mut world = World::new();
    world.break_attack = true;
    let mut instance = guard(&mut world)?;
    instance.post(Event::Engage)?;
    let report = instance.tick(0.0, &mut world)?;
    assert_eq!(report.finished, None);
    world.trace.clear();
    let report = instance.tick(0.0, &mut world)?;
    assert_eq!(report.finished, Some(Finished::Failed("broken blade")));
    assert!(instance.active().is_empty());
    assert_eq!(
        world.trace,
        [
            Step::Exit(State::Attack),
            Step::Exit(State::Combat),
            Step::Exit(State::Alive),
        ]
    );
    Ok(())
}

#[test]
fn an_event_nobody_takes_is_reported_once() -> Outcome {
    let mut world = World::new();
    let mut instance = guard(&mut world)?;
    instance.post(Event::Noise)?;
    assert_eq!(
        instance.tick(0.0, &mut world)?.unhandled,
        Some(Event::Noise)
    );
    assert_eq!(instance.tick(0.0, &mut world)?.unhandled, None);
    Ok(())
}

#[test]
fn an_event_stays_queued_when_another_rule_wins() -> Outcome {
    let mut world = World::new();
    let mut instance = guard(&mut world)?;
    instance.post(Event::Engage)?;
    instance.tick(0.0, &mut world)?;
    instance.tick(0.0, &mut world)?;
    assert_eq!(instance.active(), ATTACK);
    // The completion rule wins over an event no rule of the attack takes.
    instance.post(Event::Noise)?;
    let report = instance.tick(0.0, &mut world)?;
    assert_eq!(report.transitions, 1);
    assert_eq!(report.unhandled, None);
    assert_eq!(
        instance.tick(0.0, &mut world)?.unhandled,
        Some(Event::Noise)
    );
    Ok(())
}

#[test]
fn a_full_queue_returns_the_event() -> Outcome {
    let mut world = World::new();
    let mut instance = guard(&mut world)?;
    for _ in 0..MAX_EVENTS {
        instance.post(Event::Noise)?;
    }
    assert_eq!(instance.post(Event::Hit), Err(PostError::Full(Event::Hit)));
    assert_eq!(instance.stop(&mut world).events.count(), MAX_EVENTS);
    Ok(())
}

/// Steps from 0 to `end` with immediate edges, after one rule or none.
struct Chain {
    end: u8,
    from_start: bool,
}

const STEPS: [[u8; 1]; 12] = [[0], [1], [2], [3], [4], [5], [6], [7], [8], [9], [10], [11]];

impl Chain {
    fn next(&self, select: &mut Selection<'_, Self>) -> Option<Move<u8>> {
        let next = select.leaf()? + 1;
        if next > self.end {
            return None;
        }
        select.go(STEPS.get(usize::from(next))?, 0)
    }
}

impl Tree for Chain {
    type State = u8;
    type Event = ();
    type Failure = ();
    type Memory = ();
    type World<'w> = ();

    fn start(&self, select: &mut Selection<'_, Self>, _: &()) -> Option<Move<u8>> {
        select.go(&STEPS[0], 0)
    }

    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Self>,
        _: &(),
        _: &(),
    ) -> Option<Move<u8>> {
        (priority == Priority::Normal && select.leaf() == Some(0))
            .then(|| self.next(select))
            .flatten()
    }

    fn immediate(&self, select: &mut Selection<'_, Self>, _: &(), _: &()) -> Option<Move<u8>> {
        (self.from_start || select.leaf() != Some(0))
            .then(|| self.next(select))
            .flatten()
    }
}

#[test]
fn eight_changes_in_a_tick_are_valid_and_a_ninth_is_refused() -> Outcome {
    let mut instance = Instance::new(
        Chain {
            end: 8,
            from_start: false,
        },
        (),
        0,
    );
    instance.start(&mut ())?;
    assert_eq!(instance.tick(0.0, &mut ())?.transitions, 8);
    assert_eq!(instance.active(), [8]);

    let mut instance = Instance::new(
        Chain {
            end: 9,
            from_start: false,
        },
        (),
        0,
    );
    instance.start(&mut ())?;
    assert_eq!(instance.tick(0.0, &mut ()), Err(TickError::ChainLimit));
    assert_eq!(instance.active(), [8]);
    Ok(())
}

#[test]
fn a_start_that_chains_too_far_leaves_the_instance_stopped() {
    let mut instance = Instance::new(
        Chain {
            end: 9,
            from_start: true,
        },
        (),
        0,
    );
    assert_eq!(instance.start(&mut ()), Err(StartError::ChainLimit));
    assert!(instance.active().is_empty());
}

/// One state per level down to `depth`, with `tasks` task slots at the root;
/// an event asks for a path `next` deep.
struct Deep {
    depth: usize,
    tasks: usize,
    next: usize,
}

const DOWN: [u8; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

impl Tree for Deep {
    type State = u8;
    type Event = ();
    type Failure = ();
    type Memory = ();
    type World<'w> = ();

    fn start(&self, select: &mut Selection<'_, Self>, _: &()) -> Option<Move<u8>> {
        select.go(DOWN.get(..self.depth)?, self.depth - 1)
    }

    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Self>,
        _: &(),
        _: &(),
    ) -> Option<Move<u8>> {
        if priority != Priority::Normal || select.event().is_none() {
            return None;
        }
        Some(select.again(DOWN.get(..self.next)?, 0)?.by_event())
    }

    fn tasks(&self, state: u8) -> usize {
        if state == 0 { self.tasks } else { 0 }
    }
}

#[test]
fn a_path_or_task_set_over_the_limit_is_refused_before_anything_moves() -> Outcome {
    let deep = |depth, tasks, next| Instance::new(Deep { depth, tasks, next }, (), 0);
    deep(8, 16, 1).start(&mut ())?;
    assert_eq!(deep(9, 0, 1).start(&mut ()), Err(StartError::Depth));
    assert_eq!(deep(1, 17, 1).start(&mut ()), Err(StartError::Tasks));

    let mut instance = deep(2, 0, 9);
    instance.start(&mut ())?;
    instance.post(())?;
    assert_eq!(instance.tick(1.0, &mut ()), Err(TickError::Depth));
    assert_eq!(instance.active(), [0, 1]);
    // The event was not spent and the time was admitted.
    assert_eq!(instance.elapsed(0), Some(1.0));
    assert_eq!(instance.stop(&mut ()).events.count(), 1);
    Ok(())
}

#[test]
fn warmed_ticks_do_not_allocate() -> Outcome {
    let mut world = World::new();
    let mut instance = guard(&mut world)?;
    let mut failed = false;
    let used = measure(|| {
        for round in 0..32 {
            world.trace.clear();
            let event = match round % 4 {
                0 => Some(Event::Engage),
                2 => Some(Event::Calm),
                _ => None,
            };
            if let Some(event) = event {
                failed |= instance.post(event).is_err();
            }
            failed |= instance.tick(0.1, &mut world).is_err();
        }
    });
    assert!(!failed);
    assert_eq!(used.count_total, 0);
    Ok(())
}
