//! What the rules of a compiled tree can ask of the game.

use super::{Board, Derived, Holdings, Observed, Value};
use crate::query::distance;
use gas_core::identity::{AttributeId, EntityId};
use gas_core::tags::{Match, TagId, TagQuery};
use gas_core::world::World;

/// What the rules of a compiled tree can ask of the game.
pub struct Facts<'a> {
    pub(super) world: &'a World,
    pub(super) owner: Option<EntityId>,
    pub(super) tags: &'a [TagId],
    pub(super) queries: &'a [TagQuery],
    pub(super) holdings: Option<&'a dyn Holdings>,
    pub(super) board: Option<&'a Board>,
    pub(super) observed: Observed,
    pub(super) variables: &'static [(&'static str, Value)],
    pub(super) derived: &'static [(u16, Derived)],
    /// What a call about to be entered starts over with, by place.
    pub(super) starts: &'static [(u16, Value)],
    /// The facts that call is asked under, when there is one.
    pub(super) under: Option<&'a Facts<'a>>,
}

impl Facts<'_> {
    /// These facts as a call about to be entered reads them: its variables at
    /// these places are as they start, not as the last call left them.
    #[must_use]
    pub fn starting<'b>(&'b self, starts: &'static [(u16, Value)]) -> Facts<'b> {
        Facts {
            starts,
            under: Some(self),
            ..*self
        }
    }

    /// The number the variable at this place holds now; not a number when the
    /// game has nothing to read it from, which no rule or score takes.
    pub fn value(&self, at: usize) -> f64 {
        let mut read = self.derived.iter();
        if let Some((_, source)) = read.find(|held| usize::from(held.0) == at) {
            return self.read(at, *source);
        }
        if let Some(start) = self.start(at) {
            return start.number();
        }
        let written = self.board.and_then(|board| board.value(at));
        let declared = self.variables.get(at).map(|held| held.1);
        match written.or(declared) {
            // An actor that is gone is not the same as none.
            Some(Value::Actor(Some(id))) if self.world.tags(id).is_none() => f64::NAN,
            held => held.map_or(0.0, Value::number),
        }
    }

    /// What the variable at `at` starts over with, when a call being entered
    /// declares it.
    fn start(&self, at: usize) -> Option<Value> {
        let mut starts = self.starts.iter();
        let found = starts.find(|held| usize::from(held.0) == at);
        found
            .map(|held| held.1)
            .or_else(|| self.under.and_then(|under| under.start(at)))
    }

    /// Whether the actor holds the tag at this place of the tree's tags.
    pub fn has(&self, tag: usize) -> bool {
        let held = self.owner.and_then(|owner| self.world.tags(owner));
        match (held, self.tags.get(tag)) {
            (Some(held), Some(tag)) => held.has(*tag, Match::Hierarchical),
            _ => false,
        }
    }

    /// Whether the tags of the actor meet the nested condition of this number.
    pub fn asks(&self, query: usize) -> bool {
        let held = self.owner.and_then(|owner| self.world.tags(owner));
        let has = |tag| held.is_some_and(|held| held.has(tag, Match::Hierarchical));
        self.queries
            .get(query)
            .is_some_and(|query| query.holds_with(has))
    }

    /// How many of this item the actor holds; none without a bag.
    pub fn item_count(&self, key: u32) -> i64 {
        self.holdings.map_or(0, |held| held.item_count(key))
    }

    /// Where this quest of the actor stands; locked without a quest log.
    pub fn quest_state(&self, key: u32) -> u8 {
        self.holdings.map_or(0, |held| held.quest_state(key))
    }

    /// The value of this attribute of the actor; not a number when it has none.
    pub fn attribute(&self, key: u32) -> f64 {
        let number = u16::try_from(key).ok();
        let held = self.owner.and_then(|owner| self.world.attributes(owner));
        let value = held
            .zip(number)
            .and_then(|(held, number)| held.current(AttributeId::new(number)));
        value.map_or(f64::NAN, f64::from)
    }

    fn read(&self, at: usize, source: Derived) -> f64 {
        match source {
            Derived::Attribute(key) => self.attribute(key),
            Derived::Ratio(of, over) => {
                let ratio = self.attribute(of) / self.attribute(over);
                if ratio.is_finite() { ratio } else { f64::NAN }
            }
            Derived::Items(key) => {
                let held = self.holdings.filter(|held| held.counts_items());
                held.map_or(f64::NAN, |held| held.item_count(key) as f64)
            }
            Derived::Ready(_) => self.observed.value(at),
            Derived::Distance(to) => self.away(usize::from(to)),
        }
    }

    /// How far the actor is from the place the variable at `at` holds; not a
    /// number without a body, and until something writes the place.
    fn away(&self, at: usize) -> f64 {
        // A call about to be entered starts its places over: not written yet.
        let written = match self.start(at) {
            Some(_) => None,
            None => self.board.and_then(|board| board.value(at)),
        };
        let from = self.holdings.and_then(Holdings::position);
        match (from, written) {
            (Some(from), Some(Value::Place(to))) => distance(from, to),
            _ => f64::NAN,
        }
    }
}
