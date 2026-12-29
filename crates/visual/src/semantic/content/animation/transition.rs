//! What a transition is to be, and whether what it names is there.

use super::{Animation, AnimationCondition, AnimationError, AnimationTransition};
use crate::graph::Float;
use crate::semantic::content::PartId;

/// What a transition is to be.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransitionDraft {
    pub from: PartId,
    pub to: PartId,
    pub fade: Float,
    pub priority: u8,
    pub when: Vec<AnimationCondition>,
}

impl TransitionDraft {
    pub(super) fn as_part(&self, id: PartId) -> AnimationTransition {
        AnimationTransition {
            id,
            from: self.from,
            to: self.to,
            fade: self.fade,
            priority: self.priority,
            when: self.when.clone(),
        }
    }
}

impl Animation {
    /// Whether `draft` names what is there, or what the transition `kept`
    /// already named.
    pub(super) fn check(
        &self,
        draft: &TransitionDraft,
        kept: Option<&AnimationTransition>,
    ) -> Result<(), AnimationError> {
        let from = self.state(draft.from).is_some() || kept.is_some_and(|k| k.from == draft.from);
        let to = self.state(draft.to).is_some() || kept.is_some_and(|k| k.to == draft.to);
        let mut named = draft.when.iter().filter_map(|term| term.parameter());
        let waits = named.all(|(id, number)| {
            let same = |term: &AnimationCondition| term.parameter() == Some((id, number));
            self.is_parameter(id, number) || kept.is_some_and(|k| k.when.iter().any(same))
        });
        (from && to && waits)
            .then_some(())
            .ok_or(AnimationError::Missing)
    }
}
