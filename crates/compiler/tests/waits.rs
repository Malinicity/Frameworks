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

    /// What joins a continuation to a signal, without an engine: the test says
    /// when its object is gone and counts how often it is cut.
    #[derive(Clone, Default)]
    pub struct Tie(std::rc::Rc<std::cell::Cell<(i64, bool, u32)>>);

    impl Tie {
        pub fn new() -> Self {
            let held = match super::waits::next_order(0) {
                Ok(order) => (order, true, 0),
                Err(_) => (0, false, 0),
            };
            Self(std::rc::Rc::new(std::cell::Cell::new(held)))
        }

        pub fn lose(&self) {
            let (order, _, cut) = self.0.get();
            self.0.set((order, false, cut));
        }

        pub fn cuts(&self) -> u32 {
            self.0.get().2
        }

        pub fn order(&self) -> i64 {
            self.0.get().0
        }

        pub fn is_alive(&mut self) -> bool {
            self.0.get().1
        }

        pub fn cut(&self) {
            let (order, alive, cut) = self.0.get();
            self.0.set((order, alive, cut + 1));
        }
    }
}

/// What the trace takes from the module that shows values, which needs an
/// engine.
mod shows {
    /// The module of the generated crate asks the trace how far it got.
    pub fn swept() {
        let _ = super::trace::steps();
    }
}

/// The boundary of the generated crate, whose allocator counts for the trace:
/// it is the allocator of this test too.
#[path = "../src/emit/templates/native.rs.tmpl"]
#[allow(dead_code)]
mod native;

#[path = "../src/emit/templates/waits.rs.tmpl"]
mod waits;

#[path = "../src/emit/templates/trace.rs.tmpl"]
mod trace;

#[path = "waits/trace.rs"]
mod traced;

use support::{Fault, FaultKind, Outcome, Tie};
use waits::{End, WAITS, Waits, horizon};

/// The next continuation that resumes, and whether its signal arrived or its
/// time ran out.
fn next<T, P: Default>(held: &mut Waits<T, P>, before: i64) -> Option<(T, bool, bool, P)> {
    let (value, end): (T, End<P>) = held.take(before)?;
    let (done, late, given) = end.parts();
    Some((value, done, late, given))
}

/// The same for a wait of time alone.
fn timed(held: &mut Waits<char>, before: i64) -> Option<char> {
    let (value, done, late, ()) = next(held, before)?;
    assert!(late && !done);
    Some(value)
}

#[test]
fn time_is_waited_only_by_the_advances_of_the_owner() -> Outcome<()> {
    let mut held = Waits::new();
    held.arm(0.5, 'a', 1)?;
    let later = horizon();
    assert!(!held.advance(0.25));
    assert_eq!(held.peek(later), None);
    assert!(!held.advance(0.0), "no time passed");
    assert!(held.advance(0.25));
    assert_eq!(timed(&mut held, later), Some('a'));
    assert_eq!(timed(&mut held, later), None);
    Ok(())
}

#[test]
fn a_wait_of_no_or_negative_time_still_needs_one_advance() -> Outcome<()> {
    let mut held = Waits::new();
    held.arm(0.0, 'a', 1)?;
    held.arm(-3.0, 'b', 1)?;
    assert_eq!(held.peek(horizon()), None);
    assert!(held.advance(0.0));
    assert_eq!(timed(&mut held, horizon()), Some('a'));
    assert_eq!(timed(&mut held, horizon()), Some('b'));
    Ok(())
}

#[test]
fn a_signal_wakes_the_continuation_it_was_joined_to_and_no_other() -> Outcome<()> {
    let mut held = Waits::new();
    let ties = [Tie::new(), Tie::new()];
    for (tie, value) in ties.iter().zip(['a', 'b']) {
        held.arm_signal(tie.clone(), 0.0, value, 1)?;
    }
    assert!(!held.advance(f64::MAX), "no limit of time was given");
    let [first, second] = ties.map(|tie| tie.order());
    assert!(held.wake(second, 7));
    assert!(!held.wake(second, 8), "it waits for one emission");
    assert_eq!(next(&mut held, horizon()), Some(('b', true, false, 7)));
    assert_eq!(next(&mut held, horizon()), None);
    assert!(!held.wake(second, 9), "what resumed is not there any more");
    assert!(held.wake(first, 9));
    assert_eq!(next(&mut held, horizon()), Some(('a', true, false, 9)));
    Ok(())
}

#[test]
fn a_wait_for_a_signal_ends_in_exactly_one_way() -> Outcome<()> {
    let mut held: Waits<char, i64> = Waits::new();
    let (late, lost, both) = (Tie::new(), Tie::new(), Tie::new());
    held.arm_signal(late.clone(), 0.5, 'a', 1)?;
    held.arm_signal(lost.clone(), 0.0, 'b', 1)?;
    held.arm_signal(both.clone(), 0.5, 'c', 1)?;
    lost.lose();
    assert!(held.wake(both.order(), 3));
    assert!(held.advance(1.0));
    assert!(!held.wake(late.order(), 4), "its time had run out");
    assert_eq!((late.cuts(), both.cuts()), (1, 0));
    assert_eq!(next(&mut held, horizon()), Some(('a', false, true, 0)));
    assert_eq!(next(&mut held, horizon()), Some(('b', false, false, 0)));
    assert_eq!(next(&mut held, horizon()), Some(('c', true, false, 3)));
    let cancelled = Tie::new();
    held.arm_signal(cancelled.clone(), 0.0, 'd', 1)?;
    held.cancel();
    assert_eq!(cancelled.cuts(), 1);
    assert!(!held.wake(cancelled.order(), 5));
    assert!(next(&mut held, horizon()).is_none());
    Ok(())
}

#[test]
fn what_is_armed_after_the_horizon_waits_for_the_next_dispatch() -> Outcome<()> {
    let mut held = Waits::new();
    held.arm(0.0, 'a', 1)?;
    held.advance(0.0);
    let dispatch = horizon();
    assert_eq!(timed(&mut held, dispatch), Some('a'));
    held.arm(0.0, 'b', 1)?;
    held.advance(0.0);
    assert_eq!(timed(&mut held, dispatch), None);
    assert_eq!(timed(&mut held, horizon()), Some('b'));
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
    assert_eq!(timed(&mut held, dispatch), None);
    assert_eq!(timed(&mut held, horizon()), Some('b'));
    Ok(())
}

#[test]
fn the_seventeenth_wait_and_a_time_that_is_not_one_are_refused_at_the_node() -> Outcome<()> {
    let mut held: Waits<usize> = Waits::new();
    for at in 0..WAITS {
        held.arm_signal(Tie::new(), 0.0, at, 4)?;
    }
    let refused = Tie::new();
    assert!(held.arm_signal(refused.clone(), 0.0, 0, 4).is_err());
    assert_eq!(refused.cuts(), 1, "nothing is left joined");
    let full = Fault {
        site: 5,
        kind: FaultKind::Capacity,
    };
    assert_eq!(held.arm(1.0, 0, 5), Err(full));
    for seconds in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let refused = Fault {
            site: 6,
            kind: FaultKind::NotFinite,
        };
        assert_eq!(held.arm(seconds, 0, 6), Err(refused));
    }
    Ok(())
}

#[test]
fn the_end_of_a_job_is_told_once_and_one_never_started_is_lost() -> Outcome<()> {
    let mut held: Waits<char> = Waits::new();
    let tie = Tie::new();
    held.arm_end(Some(tie.clone()), 'a', 1)?;
    held.arm_end(None, 'b', 1)?;
    assert!(held.advance(0.1));
    assert_eq!(next(&mut held, horizon()), Some(('b', false, false, ())));
    assert!(!held.advance(0.1));
    tie.lose();
    assert!(held.advance(0.1));
    assert_eq!(tie.cuts(), 1);
    assert_eq!(next(&mut held, horizon()), Some(('a', false, false, ())));
    Ok(())
}
