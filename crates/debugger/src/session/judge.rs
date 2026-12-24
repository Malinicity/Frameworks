//! Whether the game is held at a breakpoint it reached: which instance it runs
//! for, and what the host says of it. A breakpoint it is not held at is run on
//! from.

use super::Session;
use crate::{Error, Judge, Stop};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

impl Session {
    /// Ask `judge` at every breakpoint that is reached, by a run that filters
    /// or by a step, whether the game is held there. It reads the values of the
    /// stopped frame and runs nothing of the game.
    pub fn judge_with(&mut self, judge: Judge) {
        self.judge = Some(judge);
    }

    /// Whether the game is to be held at `stop`: a breakpoint reached by an
    /// instance other than `only` (0 is every instance), or one the judge lets
    /// go by, is passed over, and the game runs on to its next stop, which is
    /// judged the same way. Only a position that proves which instance it runs
    /// for is filtered. The instances passed over are added to `passed`. Any
    /// other stop is returned as it is.
    pub fn only_instance(
        &mut self,
        mut stop: Stop,
        limit: Duration,
        only: &AtomicU64,
        passed: &mut Vec<u64>,
    ) -> Result<Stop, Error> {
        while let Stop::Breakpoint { frame, .. } = &stop {
            if !self.skip_hit(frame.address, only, passed) {
                break;
            }
            stop = self.run(limit)?;
        }
        Ok(stop)
    }

    pub(super) fn skip_hit(&mut self, at: u64, only: &AtomicU64, passed: &mut Vec<u64>) -> bool {
        self.of_another(at, only, passed) || !self.holds()
    }

    fn of_another(&self, at: u64, only: &AtomicU64, passed: &mut Vec<u64>) -> bool {
        let wanted = only.load(Ordering::Acquire);
        if wanted == 0 {
            return false;
        }
        let Some(id) = self.instance(self.role_at(at)) else {
            return false;
        };
        if id == wanted {
            return false;
        }
        if !passed.contains(&id) {
            passed.push(id);
        }
        true
    }

    /// What the judge says of the breakpoint the process is stopped at. A stop
    /// nothing can be said of is held.
    fn holds(&mut self) -> bool {
        let Some(mut judge) = self.judge.take() else {
            return true;
        };
        let held = match (self.frame(), self.registers()) {
            (Ok(frame), Ok(registers)) => {
                let points = self.points_at(frame.address);
                judge(&frame, &points, &|name, size| {
                    self.read_in(&registers, name, size)
                })
            }
            _ => true,
        };
        self.judge = Some(judge);
        held
    }
}
