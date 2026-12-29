//! Room for what a world answers about costs (receipts, checks and prices) and for what a commit
//! starts. It is made when an ability is granted, and written again only when nobody else holds it.

use super::cost::empty_charge;
use super::{
    CommitResult, CommitStatus, CostCheck, CostEntry, CostStatus, CustomCost, PreparedCost,
    ResolvedCost,
};
use crate::effects::{EffectContext, EffectDefinition, EffectSpec};
use crate::world::Limits;
use std::rc::{Rc, Weak};

/// The buffers a price is written in.
pub(crate) struct PriceRoom {
    pub entries: Vec<CostEntry>,
    pub charge: Rc<EffectDefinition>,
}

impl PriceRoom {
    /// Recover the buffers of a price nobody else can read.
    pub(crate) fn take_back(&mut self, price: ResolvedCost) {
        // A refused price carries no buffer.
        if price.entries.capacity() > self.entries.capacity() {
            self.entries = price.entries;
            self.entries.clear();
        }
    }
}

pub(crate) trait Answer {
    fn blank() -> Self;

    /// Give what a free answer holds back to its room.
    fn reclaim(&mut self, room: &mut PriceRoom);

    fn reserve(&mut self, _cooldowns: usize) {}
}

impl Answer for CommitResult {
    fn blank() -> Self {
        Self::default()
    }

    fn reclaim(&mut self, room: &mut PriceRoom) {
        if let Some(price) = self.cost.take() {
            room.take_back(price);
        }
        self.cooldowns.clear();
        self.status = CommitStatus::default();
        self.refused = None;
    }

    fn reserve(&mut self, cooldowns: usize) {
        self.cooldowns.reserve_exact(cooldowns);
    }
}

impl Answer for CostCheck {
    fn blank() -> Self {
        Self {
            status: Ok(()),
            resolved: None,
            refused: None,
        }
    }

    fn reclaim(&mut self, room: &mut PriceRoom) {
        if let Some(price) = self.resolved.take() {
            room.take_back(price);
        }
    }
}

impl Answer for ResolvedCost {
    fn blank() -> Self {
        Self::default()
    }

    fn reclaim(&mut self, room: &mut PriceRoom) {
        room.take_back(std::mem::take(self));
    }
}

/// What a slot keeps besides its answer.
pub(crate) trait Spare {
    fn new(blank: &Rc<EffectDefinition>, tags: usize) -> Self;

    /// Let go of what was applied; false while someone else still holds it.
    fn reclaim(&mut self, blank: &Rc<EffectDefinition>) -> bool;
}

impl Spare for () {
    fn new(_: &Rc<EffectDefinition>, _: usize) -> Self {}

    fn reclaim(&mut self, _: &Rc<EffectDefinition>) -> bool {
        true
    }
}

/// The specs of the two charges a commit can apply: the price and the authored cost effect.
pub(crate) type ChargeSpecs = [Rc<EffectSpec>; 2];

/// A spec with room for the tags of an owner and nothing to apply yet.
fn blank_spec(blank: &Rc<EffectDefinition>, tags: usize) -> Rc<EffectSpec> {
    let mut spec = EffectSpec::new(Rc::clone(blank), EffectContext::default(), 1.0);
    spec.source_tags = Some(Rc::new(Vec::with_capacity(tags)));
    Rc::new(spec)
}

/// Specs cooldowns are applied in, made at grants: an owner has one for every cooldown its
/// grants start, and the world `Limits::receipts` more for those still being read. One is
/// written again only once its effect is gone and nobody else reads it.
#[derive(Default)]
pub(crate) struct CooldownRoom {
    specs: Vec<Rc<EffectSpec>>,
}

impl CooldownRoom {
    /// How many cooldowns can start now, counting no further than `wanted`.
    pub(crate) fn free(&mut self, wanted: usize) -> usize {
        self.specs
            .iter_mut()
            .filter_map(|spec| Rc::get_mut(spec))
            .take(wanted)
            .count()
    }

    /// Make specs until `wanted` are free; the answer is how many were made.
    pub(crate) fn reserve(
        &mut self,
        wanted: usize,
        blank: &Rc<EffectDefinition>,
        tags: usize,
    ) -> usize {
        let missing = wanted - self.free(wanted);
        self.make(missing, blank, tags);
        missing
    }

    /// Make specs until there are `total`, held or not; the answer is how many were made.
    fn fill(&mut self, total: usize, blank: &Rc<EffectDefinition>, tags: usize) -> usize {
        let missing = total.saturating_sub(self.specs.len());
        self.make(missing, blank, tags);
        missing
    }

    fn make(&mut self, count: usize, blank: &Rc<EffectDefinition>, tags: usize) {
        self.specs.reserve_exact(count);
        self.specs
            .extend(std::iter::repeat_with(|| blank_spec(blank, tags)).take(count));
    }

    /// A spec nobody else reads, out of the room until it is put back.
    pub(crate) fn take(&mut self) -> Option<Rc<EffectSpec>> {
        let at = self
            .specs
            .iter_mut()
            .position(|spec| Rc::get_mut(spec).is_some())?;
        Some(self.specs.swap_remove(at))
    }

    pub(crate) fn put(&mut self, spec: Rc<EffectSpec>) {
        self.specs.push(spec);
    }
}

/// A prepared cost that settled, and the cost of the game's own that can prepare in it again.
type Settled = (Weak<dyn CustomCost>, Box<dyn PreparedCost>);

impl Spare for ChargeSpecs {
    fn new(blank: &Rc<EffectDefinition>, tags: usize) -> Self {
        std::array::from_fn(|_| blank_spec(blank, tags))
    }

    fn reclaim(&mut self, blank: &Rc<EffectDefinition>) -> bool {
        self.iter_mut().all(|spec| {
            let Some(held) = Rc::get_mut(spec) else {
                return false;
            };
            held.definition = Rc::clone(blank);
            true
        })
    }
}

pub(crate) struct Slot<A, E> {
    pub answer: Rc<A>,
    pub room: PriceRoom,
    pub extra: E,
}

impl<A: Answer, E: Spare> Slot<A, E> {
    /// True when nothing of the slot is held elsewhere, and its buffers are back in its room.
    fn reclaim(&mut self, blank: &Rc<EffectDefinition>) -> bool {
        let Some(answer) = Rc::get_mut(&mut self.answer) else {
            return false;
        };
        answer.reclaim(&mut self.room);
        self.extra.reclaim(blank) && Rc::get_mut(&mut self.room.charge).is_some()
    }

    fn reserve(&mut self, terms: usize, cooldowns: usize) {
        if let Some(answer) = Rc::get_mut(&mut self.answer) {
            answer.reserve(cooldowns);
        }
        self.room.entries.reserve_exact(terms);
        if let Some(charge) = Rc::get_mut(&mut self.room.charge) {
            charge.modifiers.clear();
            charge.modifiers.reserve_exact(terms);
        }
    }
}

/// At most `Limits::receipts` slots of one kind of answer.
pub(crate) struct Pool<A, E> {
    idle: Vec<Slot<A, E>>,
    made: usize,
    /// The answer when every slot is held: it is never written.
    refusal: Rc<A>,
}

impl<A: Answer, E: Spare> Pool<A, E> {
    fn new(refusal: A) -> Self {
        Self {
            idle: Vec::new(),
            made: 0,
            refusal: Rc::new(refusal),
        }
    }

    fn reserve(
        &mut self,
        limits: &Limits,
        blank: &Rc<EffectDefinition>,
        terms: usize,
        cooldowns: usize,
    ) {
        let wanted = usize::from(limits.receipts);
        if self.made == 0 {
            self.idle.reserve_exact(wanted);
        }
        while self.made < wanted {
            self.idle.push(Slot {
                answer: Rc::new(A::blank()),
                room: PriceRoom {
                    entries: Vec::new(),
                    charge: empty_charge(),
                },
                extra: E::new(blank, limits.tags as usize),
            });
            self.made += 1;
        }
        for slot in &mut self.idle {
            if slot.reclaim(blank) {
                slot.reserve(terms, cooldowns);
            }
        }
    }

    /// A slot nobody else reads, out of the pool until it is put back.
    pub(crate) fn take(&mut self, blank: &Rc<EffectDefinition>) -> Option<Slot<A, E>> {
        let at = self.idle.iter_mut().position(|slot| slot.reclaim(blank))?;
        Some(self.idle.swap_remove(at))
    }

    pub(crate) fn put(&mut self, slot: Slot<A, E>) {
        self.idle.push(slot);
    }

    pub(crate) fn refusal(&self) -> Rc<A> {
        Rc::clone(&self.refusal)
    }
}

pub(crate) struct Answers {
    pub receipts: Pool<CommitResult, ChargeSpecs>,
    pub checks: Pool<CostCheck, ()>,
    pub previews: Pool<ResolvedCost, ()>,
    /// What a free spec names, so that it holds no charge.
    pub blank: Rc<EffectDefinition>,
    /// Prepared costs of the game's own waiting to be prepared again.
    settled: Vec<Settled>,
    /// Cooldown specs for the owners whose own are still being read.
    pub spare_cooldowns: CooldownRoom,
    /// The most costs and cooldown effects room has been made for.
    reserved: Option<(usize, usize)>,
}

impl Answers {
    pub(crate) fn new() -> Self {
        Self {
            receipts: Pool::new(CommitResult {
                status: CommitStatus::CapacityExceeded,
                ..CommitResult::default()
            }),
            checks: Pool::new(CostCheck {
                status: Err(CommitStatus::CapacityExceeded),
                resolved: None,
                refused: None,
            }),
            previews: Pool::new(ResolvedCost {
                status: CostStatus::CapacityExceeded,
                ..ResolvedCost::default()
            }),
            blank: empty_charge(),
            settled: Vec::new(),
            spare_cooldowns: CooldownRoom::default(),
            reserved: None,
        }
    }

    /// Make the world's spare cooldown specs, once; the answer is how many were made.
    pub(crate) fn reserve_spare_cooldowns(&mut self, limits: &Limits) -> usize {
        let total = usize::from(limits.receipts);
        self.spare_cooldowns
            .fill(total, &self.blank, limits.tags as usize)
    }

    /// Make room to keep what abilities of `terms` costs of the game's own settle: as many
    /// commits run at once as there are receipts.
    pub(crate) fn reserve_settled(&mut self, limits: &Limits, terms: usize) {
        let wanted = usize::from(limits.receipts).saturating_mul(terms);
        if self.settled.capacity() < wanted {
            self.settled.reserve_exact(wanted - self.settled.len());
        }
    }

    /// One `cost` prepared before, if it left one.
    pub(crate) fn take_settled(
        &mut self,
        cost: &Rc<dyn CustomCost>,
    ) -> Option<Box<dyn PreparedCost>> {
        let at = self
            .settled
            .iter()
            .position(|held| std::ptr::addr_eq(held.0.as_ptr(), Rc::as_ptr(cost)))?;
        Some(self.settled.swap_remove(at).1)
    }

    /// Keep a settled cost while there is room; it is dropped otherwise.
    pub(crate) fn put_settled(
        &mut self,
        by: Weak<dyn CustomCost>,
        prepared: Box<dyn PreparedCost>,
    ) {
        if self.settled.len() == self.settled.capacity() {
            self.settled.retain(|held| held.0.strong_count() > 0);
        }
        if self.settled.len() < self.settled.capacity() {
            self.settled.push((by, prepared));
        }
    }

    /// Make room for abilities of `terms` costs and `cooldowns` cooldown effects. Only an
    /// ability larger than every one before has anything to make after the first.
    pub(crate) fn reserve(&mut self, limits: &Limits, mut terms: usize, mut cooldowns: usize) {
        if let Some((held_terms, held_cooldowns)) = self.reserved {
            if terms <= held_terms && cooldowns <= held_cooldowns {
                return;
            }
            terms = terms.max(held_terms);
            cooldowns = cooldowns.max(held_cooldowns);
        }
        self.reserved = Some((terms, cooldowns));
        self.receipts.reserve(limits, &self.blank, terms, cooldowns);
        self.checks.reserve(limits, &self.blank, terms, 0);
        self.previews.reserve(limits, &self.blank, terms, 0);
    }
}
