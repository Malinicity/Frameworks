//! The waits of the generated crate, compiled exactly as they are written
//! into it.

/// What the template takes from the support module of the generated crate.
mod support {
    #[derive(Debug, Eq, PartialEq)]
    pub enum FaultKind {
        NotFinite,
        Capacity,
    }

    #[derive(Debug, Eq, PartialEq)]
    pub struct Fault {
        pub site: u32,
        pub kind: FaultKind,
    }

    pub type Outcome<T> = Result<T, Fault>;
}

#[path = "../src/emit/templates/waits.rs.tmpl"]
mod waits;

use support::{Fault, FaultKind, Outcome};
use waits::{WAITS, Waits, horizon};

#[test]
fn time_is_waited_only_by_the_advances_of_the_owner() -> Outcome<()> {
    let mut held = Waits::new();
    held.arm(0.5, 'a', 1)?;
    let later = horizon();
    assert!(!held.advance(0.25));
    assert_eq!(held.peek(later), None);
    assert!(!held.advance(0.0), "no time passed");
    assert!(held.advance(0.25));
    assert_eq!(held.take(later), Some('a'));
    assert_eq!(held.take(later), None);
    Ok(())
}

#[test]
fn a_wait_of_no_or_negative_time_still_needs_one_advance() -> Outcome<()> {
    let mut held = Waits::new();
    held.arm(0.0, 'a', 1)?;
    held.arm(-3.0, 'b', 1)?;
    assert!(!held.wake(), "no signal is waited for");
    assert_eq!(held.peek(horizon()), None);
    assert!(held.advance(0.0));
    assert_eq!(held.take(horizon()), Some('a'));
    assert_eq!(held.take(horizon()), Some('b'));
    Ok(())
}

#[test]
fn a_signal_wakes_what_waits_for_it_once_and_time_never_does() -> Outcome<()> {
    let mut held = Waits::new();
    held.arm_signal('a', 1)?;
    held.arm_signal('b', 1)?;
    assert!(!held.advance(f32::MAX));
    assert!(held.wake());
    assert!(!held.wake(), "a second emission finds nothing waiting");
    assert_eq!(held.take(horizon()), Some('a'));
    assert_eq!(held.take(horizon()), Some('b'));
    Ok(())
}

#[test]
fn what_is_armed_after_the_horizon_waits_for_the_next_dispatch() -> Outcome<()> {
    let mut held = Waits::new();
    held.arm(0.0, 'a', 1)?;
    held.advance(0.0);
    let dispatch = horizon();
    assert_eq!(held.take(dispatch), Some('a'));
    held.arm(0.0, 'b', 1)?;
    held.advance(0.0);
    assert_eq!(held.take(dispatch), None);
    assert_eq!(held.take(horizon()), Some('b'));
    Ok(())
}

#[test]
fn a_cancelled_slot_is_reused_without_matching_an_old_dispatch() -> Outcome<()> {
    let mut held = Waits::new();
    held.arm(0.0, 'a', 1)?;
    held.advance(0.0);
    let dispatch = horizon();
    held.cancel();
    held.arm(0.0, 'b', 1)?;
    held.advance(0.0);
    assert_eq!(held.take(dispatch), None);
    assert_eq!(held.take(horizon()), Some('b'));
    Ok(())
}

#[test]
fn the_seventeenth_wait_and_a_time_that_is_not_one_are_refused_at_the_node() -> Outcome<()> {
    let mut held = Waits::new();
    for at in 0..WAITS {
        held.arm_signal(at, 4)?;
    }
    let full = Fault {
        site: 5,
        kind: FaultKind::Capacity,
    };
    assert_eq!(held.arm(1.0, 0, 5), Err(full));
    for seconds in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let refused = Fault {
            site: 6,
            kind: FaultKind::NotFinite,
        };
        assert_eq!(held.arm(seconds, 0, 6), Err(refused));
    }
    Ok(())
}
