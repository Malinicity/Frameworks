//! What gets selected: priorities, eligibility, triggers and draws.

mod support;

use states_core::{Instance, Move, Priority, Selection, Tree, highest};
use support::{ATTACK, DEAD, Event, Guard, IDLE, Memory, RECOVER, State, Step, World};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn guard(world: &mut World) -> Result<Instance<Guard>, Box<dyn std::error::Error>> {
    let mut instance = Instance::new(Guard, Memory::default(), 7);
    instance.start(world)?;
    Ok(instance)
}

fn fighting(world: &mut World) -> Result<Instance<Guard>, Box<dyn std::error::Error>> {
    let mut instance = guard(world)?;
    instance.post(Event::Engage)?;
    instance.tick(0.0, world)?;
    assert_eq!(instance.active(), ATTACK);
    world.trace.clear();
    Ok(instance)
}

#[test]
fn a_critical_rule_of_the_root_beats_a_normal_rule_of_the_leaf() -> Outcome {
    let mut world = World::new();
    let mut instance = fighting(&mut world)?;
    instance.post(Event::Die)?;
    let report = instance.tick(0.0, &mut world)?;
    assert_eq!(report.transitions, 1);
    assert_eq!(instance.active(), DEAD);
    assert_eq!(
        world.trace,
        [
            Step::Exit(State::Attack),
            Step::Exit(State::Combat),
            Step::Exit(State::Alive),
            Step::Enter(State::Dead),
        ]
    );
    Ok(())
}

#[test]
fn at_equal_priority_the_leaf_beats_its_ancestor() -> Outcome {
    let mut world = World::new();
    let mut instance = fighting(&mut world)?;
    instance.post(Event::Hit)?;
    instance.tick(0.0, &mut world)?;
    assert_eq!(instance.active(), RECOVER);
    Ok(())
}

#[test]
fn an_active_target_is_skipped_without_starving_the_next_rule() -> Outcome {
    let mut world = World::new();
    let mut instance = fighting(&mut world)?;
    instance.post(Event::Push)?;
    instance.tick(0.0, &mut world)?;
    assert_eq!(instance.active(), RECOVER);
    Ok(())
}

#[test]
fn reselecting_exits_through_the_target_and_enters_it_again() -> Outcome {
    let mut world = World::new();
    let mut instance = fighting(&mut world)?;
    instance.post(Event::Restart)?;
    instance.tick(0.0, &mut world)?;
    assert_eq!(instance.active(), ATTACK);
    assert_eq!(
        world.trace,
        [
            Step::Exit(State::Attack),
            Step::Exit(State::Combat),
            Step::Enter(State::Combat),
            Step::Enter(State::Attack),
            Step::Swing,
        ]
    );
    Ok(())
}

#[test]
fn a_sibling_transition_preserves_the_shared_ancestors() -> Outcome {
    let mut world = World::new();
    let mut instance = fighting(&mut world)?;
    instance.tick(2.0, &mut world)?;
    world.trace.clear();
    instance.post(Event::Hit)?;
    instance.tick(0.5, &mut world)?;
    assert_eq!(
        world.trace,
        [Step::Exit(State::Attack), Step::Enter(State::Recover)]
    );
    assert_eq!(instance.elapsed(1), Some(2.5));
    assert_eq!(instance.elapsed(2), Some(0.0));
    Ok(())
}

#[test]
fn a_completed_required_task_fires_the_completion_rule_on_the_next_tick() -> Outcome {
    let mut world = World::new();
    let mut instance = fighting(&mut world)?;
    // The first pass ran when the attack was entered; the second completes it.
    instance.tick(0.1, &mut world)?;
    assert_eq!(instance.active(), ATTACK);
    let report = instance.tick(0.1, &mut world)?;
    assert_eq!(report.transitions, 1);
    assert_eq!(instance.active(), RECOVER);
    Ok(())
}

#[test]
fn a_delay_rule_waits_for_its_level_to_be_that_old() -> Outcome {
    let mut world = World::new();
    let mut instance = fighting(&mut world)?;
    instance.post(Event::Hit)?;
    instance.tick(0.0, &mut world)?;
    instance.tick(0.75, &mut world)?;
    assert_eq!(instance.active(), RECOVER);
    instance.tick(0.25, &mut world)?;
    assert_eq!(instance.active(), IDLE);
    Ok(())
}

/// Draws among weights and can refuse what it drew.
struct Draws;

#[derive(Default)]
struct Table {
    refuse: bool,
    drawn: Vec<usize>,
}

const SLOTS: [[u8; 1]; 2] = [[0], [1]];

impl Tree for Draws {
    type State = u8;
    type Event = ();
    type Failure = ();
    type Memory = ();
    type World<'w> = std::cell::RefCell<Table>;

    fn start(&self, select: &mut Selection<'_, Self>, _: &Self::World<'_>) -> Option<Move<u8>> {
        select.go(&SLOTS[0], 0)
    }

    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Self>,
        _: &(),
        world: &Self::World<'_>,
    ) -> Option<Move<u8>> {
        if priority != Priority::Normal {
            return None;
        }
        let drawn = select.draw(&[1, 0, 1, 1, 1, 1, 1, 1])?;
        let mut table = world.borrow_mut();
        table.drawn.push(drawn);
        if table.refuse {
            return None;
        }
        select.again(&SLOTS[1], 0)
    }
}

#[test]
fn a_refused_draw_leaves_the_seed_and_a_committed_one_advances_it() -> Outcome {
    let mut world = std::cell::RefCell::new(Table {
        refuse: true,
        drawn: Vec::new(),
    });
    let mut instance = Instance::new(Draws, (), 11);
    instance.start(&mut world)?;
    instance.tick(0.0, &mut world)?;
    instance.tick(0.0, &mut world)?;
    world.borrow_mut().refuse = false;
    for _ in 0..24 {
        instance.tick(0.0, &mut world)?;
    }
    let drawn = world.into_inner().drawn;
    assert_eq!(drawn[0], drawn[1]);
    assert_eq!(drawn[1], drawn[2]);
    assert!(drawn[2..].iter().any(|choice| *choice != drawn[2]));
    assert!(!drawn.contains(&1), "a zero weight was drawn: {drawn:?}");
    // What this seed draws is what a saved instance goes on to draw.
    assert_eq!(
        drawn[2..],
        [
            2, 4, 0, 0, 4, 3, 7, 4, 0, 5, 3, 5, 6, 0, 7, 6, 0, 3, 3, 6, 0, 2, 7, 2
        ]
    );
    Ok(())
}

#[test]
fn the_highest_score_wins_ties_by_authored_order_and_rejects_non_finite() {
    assert_eq!(highest(&[1.0, 3.0, 3.0]), Some(1));
    assert_eq!(highest(&[-2.0, -5.0]), Some(0));
    assert_eq!(highest(&[1.0, f64::NAN]), None);
    assert_eq!(highest(&[f64::INFINITY]), None);
    assert_eq!(highest(&[]), None);
}
