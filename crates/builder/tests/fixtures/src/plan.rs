//! A case written as the script it replaces: things to do, with waits between them.

use crate::Scenario;
use godot::classes::Node;
use godot::prelude::*;
use std::collections::VecDeque;

type Job = Box<dyn FnMut(&mut Gd<Node>)>;
type Test = Box<dyn FnMut(&mut Gd<Node>) -> bool>;

enum Step {
    Do(Job),
    Frames(u32),
    Seconds(f64),
    Until(Test),
    Over,
}

/// What a case does, in order. A wait of frames or seconds is what `await` is in a script.
#[derive(Default)]
pub(crate) struct Plan {
    steps: VecDeque<Step>,
}

impl Plan {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn run(mut self, job: impl FnMut(&mut Gd<Node>) + 'static) -> Self {
        self.steps.push_back(Step::Do(Box::new(job)));
        self
    }

    pub(crate) fn frames(mut self, count: u32) -> Self {
        self.steps.push_back(Step::Frames(count));
        self
    }

    pub(crate) fn seconds(mut self, time: f64) -> Self {
        self.steps.push_back(Step::Seconds(time));
        self
    }

    pub(crate) fn until(mut self, test: impl FnMut(&mut Gd<Node>) -> bool + 'static) -> Self {
        self.steps.push_back(Step::Until(Box::new(test)));
        self
    }

    /// The case ends here, whatever else is planned.
    pub(crate) fn over(mut self) -> Self {
        self.steps.push_back(Step::Over);
        self
    }

    /// Do what comes before the first wait, as a script does in its first call.
    pub(crate) fn begin(mut self, host: &mut Gd<Node>) -> Box<dyn Scenario> {
        self.go(host, None);
        Box::new(self)
    }

    fn go(&mut self, host: &mut Gd<Node>, delta: Option<f64>) -> bool {
        // A wait reached in this call does not count this call as time that passed.
        let mut arrived = delta.is_none();
        loop {
            let Some(step) = self.steps.front_mut() else {
                return true;
            };
            match step {
                Step::Do(job) => job(host),
                Step::Over => return true,
                Step::Frames(count) => {
                    if arrived {
                        return false;
                    }
                    *count = count.saturating_sub(1);
                    if *count > 0 {
                        return false;
                    }
                }
                Step::Seconds(left) => {
                    if arrived {
                        return false;
                    }
                    *left -= delta.map_or(0.0, |passed| passed);
                    if *left > 0.0 {
                        return false;
                    }
                }
                Step::Until(test) => {
                    if !test(host) {
                        return false;
                    }
                }
            }
            self.steps.pop_front();
            arrived = true;
        }
    }
}

impl Scenario for Plan {
    fn step(&mut self, host: &mut Gd<Node>, delta: f64) -> bool {
        self.go(host, Some(delta))
    }
}

impl Plan {
    /// Wait for `seconds` of the clock of the machine, a frame at a time.
    pub(crate) fn wait_for(self, seconds: f64) -> Self {
        let started = std::rc::Rc::new(std::cell::Cell::new(None::<u64>));
        self.until(move |_| {
            let now = godot::classes::Time::singleton().get_ticks_msec();
            let from = started.get().map_or(now, |held| held);
            started.set(Some(from));
            #[expect(clippy::cast_precision_loss, reason = "a count of milliseconds")]
            let passed = (now - from) as f64;
            passed >= seconds * 1000.0
        })
    }
}

/// A plan whose waits are counted in physics steps, as `await physics_frame` is.
struct OnPhysics(Plan);

impl Scenario for OnPhysics {
    fn step(&mut self, _host: &mut Gd<Node>, _delta: f64) -> bool {
        false
    }

    fn physics(&mut self, host: &mut Gd<Node>, delta: f64) -> bool {
        self.0.step(host, delta)
    }
}

impl Plan {
    /// Like `begin`, with the waits counted in physics steps.
    pub(crate) fn begin_physics(mut self, host: &mut Gd<Node>) -> Box<dyn Scenario> {
        self.go(host, None);
        Box::new(OnPhysics(self))
    }
}

impl Plan {
    /// Wait until `test` holds, at most `seconds` of the clock of the machine; a wait that runs out
    /// says so and goes on.
    pub(crate) fn until_within(
        self,
        seconds: f64,
        mut test: impl FnMut(&mut Gd<Node>) -> bool + 'static,
    ) -> Self {
        let end = std::rc::Rc::new(std::cell::Cell::new(None::<u64>));
        self.until(move |host| {
            let now = godot::classes::Time::singleton().get_ticks_msec();
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a count of milliseconds"
            )]
            let limit = *end.get().get_or_insert(now + (seconds * 1000.0) as u64);
            end.set(Some(limit));
            if test(host) {
                return true;
            }
            if now > limit {
                crate::say(&[godot::builtin::Variant::from("LATE")]);
                return true;
            }
            false
        })
    }
}

impl Plan {
    /// Do what comes before the first wait, for a plan that goes on being stepped by its owner.
    pub(crate) fn start(&mut self, host: &mut Gd<Node>) {
        self.go(host, None);
    }
}
