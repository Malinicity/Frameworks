//! The requests of one simulation context. The host advances it once a step,
//! however many ask.

use super::job::Job;
use super::{Asked, Candidate, Outcome, Pick, Point, Probe, Profile, QueryCode};

/// One request of one service; it stops meaning anything once released.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Handle {
    service: u32,
    slot: u16,
    generation: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// No slot is free.
    Full,
    /// The query or what it is asked cannot run.
    Invalid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Poll {
    Pending,
    Ready(Outcome),
    Stale,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TakeError {
    Stale,
    Pending,
    /// The destination is too small; the answer is still there.
    Room,
    Failed(super::Failure),
}

struct Slot {
    generation: u32,
    held: bool,
    job: Job,
}

pub struct Queries {
    id: u32,
    profile: Profile,
    slots: Box<[Slot]>,
    cursor: usize,
}

impl Queries {
    /// None when the profile has no slot or a free or unpayable operation.
    #[must_use]
    pub fn new(id: u32, profile: Profile) -> Option<Self> {
        let costs = profile.costs;
        let each = [
            costs.point,
            costs.overlap,
            costs.ray,
            costs.path,
            costs.project,
            costs.targets,
        ];
        let payable = each.iter().all(|cost| (1..=profile.budget).contains(cost));
        if profile.slots == 0 || !payable {
            return None;
        }
        let slot = |_| Slot {
            generation: 0,
            held: false,
            job: Job::new(),
        };
        Some(Self {
            id,
            profile,
            slots: (0..profile.slots).map(slot).collect(),
            cursor: 0,
        })
    }

    pub fn request(
        &mut self,
        code: &'static dyn QueryCode,
        asked: Asked,
    ) -> Result<Handle, Refusal> {
        if !self.runs(code, &asked) {
            return Err(Refusal::Invalid);
        }
        // A slot that used up its generations is never given again.
        let free = self.slots.iter_mut().zip(0u16..);
        let mut free = free.filter(|(slot, _)| !slot.held && slot.generation < u32::MAX);
        let (slot, at) = free.next().ok_or(Refusal::Full)?;
        slot.generation += 1;
        slot.held = true;
        slot.job.start(code, asked);
        Ok(Handle {
            service: self.id,
            slot: at,
            generation: slot.generation,
        })
    }

    fn runs(&self, code: &'static dyn QueryCode, asked: &Asked) -> bool {
        let places = asked.origin.iter().chain(&asked.target);
        let finite = asked.yaw.is_finite() && places.into_iter().all(|part| part.is_finite());
        let picks = match code.pick() {
            Pick::Best => true,
            Pick::TopK(k) => k > 0,
            Pick::RandomTop(percent) => (1..=100).contains(&percent),
        };
        let payable = (0..code.stages()).all(|stage| {
            let cost = code.cost(stage, &self.profile.costs);
            cost <= self.profile.budget
        });
        finite && picks && payable && code.generator().count(0).is_some()
    }

    /// Spend one step's work: one operation a visit, round the requests, and
    /// the next step starts at the first one this step could not pay.
    /// A step with nothing to do starts the turn over, so a restored service and
    /// one that never stopped go on alike.
    pub fn advance(&mut self, probe: &mut dyn Probe) {
        let waiting = |slot: &Slot| slot.held && slot.job.outcome().is_none();
        if !self.slots.iter().any(waiting) {
            self.cursor = 0;
            return;
        }
        let mut budget = self.profile.budget;
        let mut idle = 0;
        let count = self.slots.len();
        while idle < count {
            let Some(slot) = self.slots.get_mut(self.cursor) else {
                self.cursor = 0;
                continue;
            };
            if slot.held && slot.job.outcome().is_none() {
                let cost = slot.job.cost(&self.profile.costs);
                let Some(left) = budget.checked_sub(cost) else {
                    return;
                };
                probe.serve(slot.job.owner(), slot.job.name());
                // A request whose world is not ready spends nothing.
                if slot.job.advance(probe) {
                    budget = left;
                    idle = 0;
                } else {
                    idle += 1;
                }
            } else {
                idle += 1;
            }
            self.cursor += 1;
            if self.cursor >= count {
                self.cursor = 0;
            }
        }
    }

    fn slot(&mut self, handle: Handle) -> Option<&mut Slot> {
        if handle.service != self.id {
            return None;
        }
        let slot = self.slots.get_mut(usize::from(handle.slot))?;
        (slot.held && slot.generation == handle.generation).then_some(slot)
    }

    #[must_use]
    pub fn poll(&self, handle: Handle) -> Poll {
        let slot = self.slots.get(usize::from(handle.slot));
        let slot = slot.filter(|slot| {
            handle.service == self.id && slot.held && slot.generation == handle.generation
        });
        match slot {
            None => Poll::Stale,
            Some(slot) => slot.job.outcome().map_or(Poll::Pending, Poll::Ready),
        }
    }

    /// Every point of a request not yet taken, for showing how it was answered.
    pub fn candidates(&self, handle: Handle) -> impl Iterator<Item = Candidate> {
        let slot = self.slots.get(usize::from(handle.slot));
        let slot = slot.filter(|slot| {
            handle.service == self.id && slot.held && slot.generation == handle.generation
        });
        slot.into_iter().flat_map(|slot| slot.job.candidates())
    }

    /// The entity the best point of a ready answer not yet taken was made
    /// around; none for a query that does not make its points around them.
    pub fn chosen(&self, handle: Handle) -> Option<i64> {
        let slot = self.slots.get(usize::from(handle.slot))?;
        let held = handle.service == self.id && slot.held && slot.generation == handle.generation;
        let ranked = matches!(slot.job.outcome(), Some(Outcome::Ranked(_)));
        (held && ranked).then(|| slot.job.chosen())?
    }

    /// Copy the answer, best first, and release the request; the number copied.
    pub fn take(&mut self, handle: Handle, out: &mut [Point]) -> Result<usize, TakeError> {
        let slot = self.slot(handle).ok_or(TakeError::Stale)?;
        let count = match slot.job.outcome().ok_or(TakeError::Pending)? {
            Outcome::Ranked(count) => usize::from(count),
            Outcome::Empty => 0,
            Outcome::Failed(why) => {
                slot.held = false;
                return Err(TakeError::Failed(why));
            }
        };
        let out = out.get_mut(..count).ok_or(TakeError::Room)?;
        for (rank, into) in out.iter_mut().enumerate() {
            if let Some(point) = slot.job.ranked(rank) {
                *into = point;
            }
        }
        slot.held = false;
        Ok(count)
    }

    /// Drop a request and what it found. False when it is not one.
    pub fn cancel(&mut self, handle: Handle) -> bool {
        let slot = self.slot(handle);
        slot.map(|slot| slot.held = false).is_some()
    }

    /// Drop every request of an owner that is going.
    pub fn release(&mut self, owner: u64) {
        for slot in &mut self.slots {
            if slot.held && slot.job.owner() == owner {
                slot.held = false;
            }
        }
    }
}
