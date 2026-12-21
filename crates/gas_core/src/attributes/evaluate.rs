//! What an attribute would be, without writing it.

use super::{
    Aggregate, AggregatorPolicy, AttributeError, AttributeRef, Attributes, BaseWrite, CHANNELS,
    Contribution, Winner, aggregate,
};
use crate::identity::AttributeId;

/// A composed value, before and after its set's rule.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Evaluation {
    pub raw: f64,
    pub value: f64,
    pub winner: Option<Winner>,
}

/// Every channel there is.
const ALL_CHANNELS: u8 = CHANNELS as u8 - 1;

impl Attributes {
    fn policy(&self, index: usize) -> AggregatorPolicy {
        let named = self
            .slots
            .get(index)
            .and_then(|slot| Some((self.rules(slot.set)?, slot.id)));
        match named {
            Some((rules, id)) => rules.aggregator_policy(id),
            None => AggregatorPolicy::All,
        }
    }

    /// The modifiers of an attribute, without one application and with others.
    fn projected<'a>(
        &'a self,
        id: AttributeId,
        additional: &'a [Contribution],
        excluded: Option<u64>,
    ) -> impl Iterator<Item = &'a Contribution> + Clone {
        self.contributions(id)
            .iter()
            .filter(move |term| Some(term.application) != excluded)
            .chain(additional.iter().filter(move |term| term.attribute == id))
    }

    fn compose<'a>(
        &self,
        index: usize,
        base: f64,
        terms: impl Iterator<Item = &'a Contribution> + Clone,
        through_channel: u8,
    ) -> Result<Aggregate, AttributeError> {
        let policy = self.policy(index);
        Ok(aggregate(
            base,
            terms,
            policy,
            self.profile(),
            through_channel,
        )?)
    }

    fn guarded(&self, index: usize, proposed: f64) -> Result<f64, AttributeError> {
        let slot = self.slots.get(index).ok_or(AttributeError::NotFound)?;
        let rules = self.rules(slot.set).ok_or(AttributeError::NotFound)?;
        let value = rules.pre_attribute_change(slot.id, proposed, self);
        if value.is_finite() {
            Ok(value)
        } else {
            Err(AttributeError::NonFinite)
        }
    }

    pub(super) fn evaluate_over(
        &self,
        index: usize,
        base: f64,
        additional: &[Contribution],
        excluded: Option<u64>,
    ) -> Result<Evaluation, AttributeError> {
        let slot = self.slots.get(index).ok_or(AttributeError::NotFound)?;
        let terms = self.projected(slot.id, additional, excluded);
        let made = self.compose(index, base, terms, ALL_CHANNELS)?;
        Ok(Evaluation {
            raw: made.value,
            value: self.guarded(index, made.value)?,
            winner: made.winner,
        })
    }

    /// The value with a staged base, more modifiers or one application left out.
    pub fn evaluate(
        &self,
        id: AttributeId,
        write: Option<&BaseWrite>,
        additional: &[Contribution],
        excluded: Option<u64>,
    ) -> Result<Evaluation, AttributeError> {
        let index = self.position(id).ok_or(AttributeError::NotFound)?;
        let held = self.slots.get(index).ok_or(AttributeError::NotFound)?;
        let base = write.map_or(held.base, BaseWrite::committed);
        self.evaluate_over(index, base, additional, excluded)
    }

    /// The composition up to a channel, which no rule has guarded yet.
    pub fn value_up_to_channel(
        &self,
        reference: AttributeRef,
        through_channel: u8,
    ) -> Result<f64, AttributeError> {
        let index = self.referenced(reference).ok_or(AttributeError::NotFound)?;
        let slot = self.slots.get(index).ok_or(AttributeError::NotFound)?;
        let terms = self.contributions(slot.id).iter();
        Ok(self
            .compose(index, slot.base, terms, through_channel)?
            .value)
    }

    /// Whether these modifiers could stand beside the ones that already do.
    pub fn validate(
        &self,
        additional: &[Contribution],
    ) -> Result<(), (AttributeId, AttributeError)> {
        for (seen, term) in additional.iter().enumerate() {
            let id = term.attribute;
            let repeated = additional
                .iter()
                .take(seen)
                .any(|earlier| earlier.attribute == id);
            if repeated {
                continue;
            }
            self.evaluate(id, None, additional, None)
                .map_err(|error| (id, error))?;
        }
        Ok(())
    }
}
