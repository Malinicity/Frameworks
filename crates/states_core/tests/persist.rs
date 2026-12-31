//! Saving a running tree without touching it, and restoring it without
//! repeating what it did.

mod support;

// A game saves its own tree naming only this crate: its modules depend on no other.
use states_core::{Instance, Persist, Reader, RestoreError, SaveError, SnapshotError, Writer};
use std::error::Error;
use support::{ATTACK, Event, Guard, IDLE, Memory, State, Step, World};

type Outcome = Result<(), Box<dyn Error>>;

/// A snapshot error as one that `?` can carry.
#[derive(Debug)]
struct Sealed(SnapshotError);

impl std::fmt::Display for Sealed {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, out)
    }
}

impl Error for Sealed {}

const EVENTS: [Event; 7] = [
    Event::Die,
    Event::Engage,
    Event::Hit,
    Event::Calm,
    Event::Push,
    Event::Restart,
    Event::Noise,
];
const PATHS: [&[State]; 4] = [IDLE, ATTACK, support::RECOVER, support::DEAD];
const GUARD: u64 = 0x6775_6172_6401;

impl Persist for Guard {
    fn identity(&self) -> (u64, u64) {
        (GUARD, 1)
    }
    const EVENT_BYTES: usize = 1;
    const FAILURE_BYTES: usize = 0;
    const MEMORY_BYTES: usize = 12;

    fn state_id(&self, state: State) -> u16 {
        match state {
            State::Alive => 1,
            State::Idle => 2,
            State::Combat => 3,
            State::Attack => 4,
            State::Recover => 5,
            State::Dead => 6,
        }
    }

    fn path(&self, leaf: u16) -> Option<&'static [State]> {
        let found = |path: &&[State]| path.last().is_some_and(|last| self.state_id(*last) == leaf);
        PATHS.into_iter().find(found)
    }

    fn write_event(&self, event: Event, out: &mut Writer) {
        let at = EVENTS.iter().position(|known| *known == event);
        // An event nothing knows is written as one nothing reads.
        let mut code = u8::MAX;
        if let Some(at) = at.and_then(|at| u8::try_from(at).ok()) {
            code = at;
        }
        out.u8(code);
    }

    fn read_event(&self, from: &mut Reader<'_>) -> Result<Event, SnapshotError> {
        let at = usize::from(from.u8()?);
        EVENTS.get(at).copied().ok_or(SnapshotError::Invalid)
    }

    fn write_failure(&self, _: &'static str, _: &mut Writer) {}

    fn read_failure(&self, _: &mut Reader<'_>) -> Result<&'static str, SnapshotError> {
        Ok("broken blade")
    }

    fn write_memory(&self, memory: &Memory, out: &mut Writer) {
        out.u32(memory.swings);
        out.u64(memory.delta.to_bits());
    }

    fn read_memory(&self, from: &mut Reader<'_>) -> Result<Memory, SnapshotError> {
        Ok(Memory {
            swings: from.u32()?,
            delta: f64::from_bits(from.u64()?),
        })
    }
}

/// A guard one swing into an attack, with an event waiting.
fn attacking(world: &mut World) -> Result<Instance<Guard>, Box<dyn Error>> {
    let mut instance = Instance::new(Guard, Memory::default(), 7);
    instance.start(world)?;
    instance.post(Event::Engage)?;
    instance.tick(0.5, world)?;
    instance.post(Event::Noise)?;
    Ok(instance)
}

fn fresh() -> Instance<Guard> {
    Instance::new(Guard, Memory::default(), 0)
}

#[test]
fn a_restored_tree_goes_on_as_the_saved_one() -> Outcome {
    let mut world = World::new();
    let mut live = attacking(&mut world)?;
    let record = live.save()?;
    let mut other = World::new();
    let mut back = fresh();
    assert_eq!(back.restore(&record, &mut other)?.count(), 0);
    assert!(other.trace.is_empty(), "nothing is entered or repeated");
    assert_eq!(back.active(), ATTACK);
    assert_eq!(back.memory().swings, 1);
    for depth in 0..3 {
        assert_eq!(back.elapsed(depth), live.elapsed(depth));
    }
    for _ in 0..3 {
        let (one, two) = (live.tick(0.25, &mut world)?, back.tick(0.25, &mut other)?);
        assert_eq!(one, two);
        assert_eq!(live.active(), back.active());
        assert_eq!(live.memory().swings, back.memory().swings);
    }
    Ok(())
}

#[test]
fn a_tree_saved_before_its_first_pass_keeps_it() -> Outcome {
    let mut world = World::new();
    let mut live = Instance::new(Guard, Memory::default(), 7);
    live.start(&mut world)?;
    live.post(Event::Engage)?;
    let record = live.save()?;
    let mut back = fresh();
    back.restore(&record, &mut world)?;
    live.tick(2.0, &mut world)?;
    back.tick(2.0, &mut world)?;
    assert_eq!(live.memory().delta, back.memory().delta);
    Ok(())
}

#[test]
fn saving_changes_nothing() -> Outcome {
    let mut world = World::new();
    let live = attacking(&mut world)?;
    let steps = world.trace.len();
    assert_eq!(live.save()?, live.save()?);
    assert_eq!(world.trace.len(), steps);
    assert_eq!(live.active(), ATTACK);
    Ok(())
}

#[test]
fn a_restore_replaces_only_what_differs_and_hands_back_the_events() -> Outcome {
    let mut world = World::new();
    let record = attacking(&mut world)?.save()?;
    let mut live = Instance::new(Guard, Memory::default(), 1);
    live.start(&mut world)?;
    live.post(Event::Calm)?;
    world.trace.clear();
    let dropped: Vec<Event> = live.restore(&record, &mut world)?.collect();
    assert_eq!(dropped, [Event::Calm]);
    // Alive is in both paths and stays.
    assert_eq!(world.trace, [Step::Exit(State::Idle)]);
    assert_eq!(live.active(), ATTACK);
    Ok(())
}

#[test]
fn a_stopped_tree_is_not_saved() -> Outcome {
    let mut instance = fresh();
    assert_eq!(instance.save(), Err(SaveError::Stopped));
    let mut world = World::new();
    instance.start(&mut world)?;
    instance.stop(&mut world);
    assert_eq!(instance.save(), Err(SaveError::Stopped));
    Ok(())
}

/// The record with its body changed and sealed again.
fn resealed(record: &[u8], change: impl FnOnce(&mut Vec<u8>)) -> Result<Vec<u8>, Sealed> {
    let truncated = Sealed(SnapshotError::Truncated);
    let mut body = record.get(18..).ok_or(truncated)?.to_vec();
    change(&mut body);
    let mut out = Writer::new(u32::from_le_bytes(*b"STS1"), 1);
    for byte in body {
        out.u8(byte);
    }
    out.finish().map_err(Sealed)
}

fn put(body: &mut [u8], at: usize, bytes: &[u8]) {
    if let Some(place) = body.get_mut(at..at + bytes.len()) {
        place.copy_from_slice(bytes);
    }
}

#[test]
fn every_bad_record_is_refused_and_the_destination_stays() -> Outcome {
    let mut world = World::new();
    let record = attacking(&mut world)?.save()?;
    let mut damaged = record.clone();
    if let Some(last) = damaged.last_mut() {
        *last ^= 1;
    }
    let invalid = RestoreError::Record(SnapshotError::Invalid);
    let count_at = record.len() - 18 - 2;
    let cases = [
        (damaged, RestoreError::Record(SnapshotError::Damaged)),
        (
            resealed(&record, |body| put(body, 0, &[0]))?,
            RestoreError::Tree,
        ),
        (
            resealed(&record, |body| put(body, 8, &[2]))?,
            RestoreError::Changed(GUARD),
        ),
        (
            resealed(&record, |body| put(body, 16, &[9]))?,
            RestoreError::Path,
        ),
        (
            resealed(&record, |body| put(body, 17, &[99, 0]))?,
            RestoreError::Path,
        ),
        (
            resealed(&record, |body| put(body, 19, &[99, 0]))?,
            RestoreError::Path,
        ),
        (
            resealed(&record, |body| {
                put(body, 21, &f64::NAN.to_bits().to_le_bytes())
            })?,
            invalid,
        ),
        (
            resealed(&record, |body| put(body, count_at, &[17]))?,
            invalid,
        ),
        (
            resealed(&record, |body| body.push(0))?,
            RestoreError::Record(SnapshotError::Trailing),
        ),
    ];
    let mut live = Instance::new(Guard, Memory::default(), 1);
    live.start(&mut world)?;
    live.post(Event::Calm)?;
    world.trace.clear();
    for (bytes, expected) in cases {
        let result = live.restore(&bytes, &mut world).map(|_| ());
        assert_eq!(result, Err(expected));
    }
    assert!(world.trace.is_empty());
    assert_eq!(live.active(), IDLE);
    assert!(live.stop(&mut world).events.eq([Event::Calm]));
    Ok(())
}
