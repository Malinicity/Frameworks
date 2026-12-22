//! Trees written by hand, on the same path compiled ones take.
#![allow(dead_code, reason = "each test binary uses a part of the support")]

use states_core::{Level, Move, Priority, Selection, Status, Tree};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Alive,
    Idle,
    Combat,
    Attack,
    Recover,
    Dead,
}

pub const IDLE: &[State] = &[State::Alive, State::Idle];
pub const ATTACK: &[State] = &[State::Alive, State::Combat, State::Attack];
pub const RECOVER: &[State] = &[State::Alive, State::Combat, State::Recover];
pub const DEAD: &[State] = &[State::Dead];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    Die,
    Engage,
    Hit,
    Calm,
    /// Asks for a target that is active already, then for another.
    Push,
    /// Asks to select Combat again.
    Restart,
    Noise,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Enter(State),
    Exit(State),
    Swing,
}

#[derive(Debug)]
pub struct World {
    pub trace: Vec<Step>,
    pub break_attack: bool,
    /// The guard answers a broken attack by recovering.
    pub recovers: bool,
}

impl World {
    pub fn new() -> Self {
        Self {
            trace: Vec::with_capacity(1024),
            break_attack: false,
            recovers: false,
        }
    }
}

#[derive(Debug, Default)]
pub struct Memory {
    pub swings: u32,
    pub delta: f64,
}

/// A guard who idles, fights and dies.
pub struct Guard;

type Choice = Option<Move<State>>;

fn attack(select: &mut Selection<'_, Guard>) -> Choice {
    match select.event() {
        Some(Event::Die | Event::Hit) => Some(select.go(RECOVER, 2)?.by_event()),
        Some(Event::Push) => {
            let active = select.go(ATTACK, 1);
            match active {
                Some(choice) => Some(choice.by_event()),
                None => Some(select.go(RECOVER, 2)?.by_event()),
            }
        }
        _ if select.outcome(2) == Status::Succeeded => select.go(RECOVER, 2),
        _ => None,
    }
}

fn combat(select: &mut Selection<'_, Guard>) -> Choice {
    match select.event() {
        Some(Event::Calm) => Some(select.go(IDLE, 1)?.by_event()),
        _ => None,
    }
}

fn alive(select: &mut Selection<'_, Guard>) -> Choice {
    match select.event() {
        Some(Event::Hit) => Some(select.go(IDLE, 1)?.by_event()),
        Some(Event::Restart) => Some(select.again(ATTACK, 1)?.by_event()),
        _ => None,
    }
}

impl Tree for Guard {
    type State = State;
    type Event = Event;
    type Failure = &'static str;
    type Memory = Memory;
    type World<'w> = World;

    fn start(&self, select: &mut Selection<'_, Self>, _: &World) -> Choice {
        select.go(IDLE, 1)
    }

    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Self>,
        _: &Memory,
        world: &World,
    ) -> Choice {
        match (select.leaf()?, priority) {
            (State::Attack, Priority::Normal)
                if world.recovers && matches!(select.outcome(2), Status::Failed(_)) =>
            {
                select.go(RECOVER, 2)
            }
            (State::Dead, _) => None,
            (_, Priority::Critical) if select.event() == Some(Event::Die) => {
                Some(select.go(DEAD, 0)?.by_event())
            }
            (State::Idle, Priority::Normal) if select.event() == Some(Event::Engage) => {
                Some(select.go(ATTACK, 2)?.by_event())
            }
            (State::Attack, Priority::Normal) => attack(select)
                .or_else(|| combat(select))
                .or_else(|| alive(select)),
            (State::Recover, Priority::Normal) => {
                if select.elapsed(2) >= 1.0 {
                    return select.go(IDLE, 1);
                }
                combat(select).or_else(|| alive(select))
            }
            _ => None,
        }
    }

    fn tasks(&self, state: State) -> usize {
        usize::from(state == State::Attack)
    }

    fn enter(&self, state: State, memory: &mut Memory, world: &mut World) {
        if state == State::Attack {
            memory.swings = 0;
        }
        world.trace.push(Step::Enter(state));
    }

    fn exit(&self, state: State, _: &mut Memory, world: &mut World) {
        world.trace.push(Step::Exit(state));
    }

    fn tick(
        &self,
        state: State,
        level: &mut Level<'_, &'static str>,
        memory: &mut Memory,
        world: &mut World,
    ) {
        if state != State::Attack {
            return;
        }
        let delta = level.delta();
        level.required(0, || {
            memory.swings += 1;
            memory.delta = delta;
            world.trace.push(Step::Swing);
            if world.break_attack {
                Status::Failed("broken blade")
            } else if memory.swings >= 2 {
                Status::Succeeded
            } else {
                Status::Running
            }
        });
    }
}
