//! The commands on a state machine: each leaves it whole, or changes nothing.
//! None of them makes a transition name what is not there.

use super::{
    Animation, AnimationCondition, AnimationError, AnimationParameter, AnimationState,
    AnimationTransition,
};
use crate::graph::{Float, SymbolId};
use crate::semantic::content::{ContentError, PartId};

/// What a transition is to be.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TransitionDraft {
    pub from: PartId,
    pub to: PartId,
    pub fade: Float,
    pub priority: u8,
    pub condition: AnimationCondition,
}

impl TransitionDraft {
    const fn as_part(self, id: PartId) -> AnimationTransition {
        AnimationTransition {
            id,
            from: self.from,
            to: self.to,
            fade: self.fade,
            priority: self.priority,
            condition: self.condition,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnimationEdit {
    AddState {
        name: Box<str>,
        clip: Box<str>,
    },
    RenameState {
        state: PartId,
        name: Box<str>,
    },
    SetClip {
        state: PartId,
        clip: Box<str>,
    },
    /// The transitions that name it stay and say so.
    DeleteState(PartId),
    SetEntry(PartId),
    /// Which class builds it, and where the player with its clips is.
    Bind {
        class: Option<SymbolId>,
        player: Box<str>,
    },
    AddTransition(TransitionDraft),
    SetTransition {
        transition: PartId,
        draft: TransitionDraft,
    },
    RemoveTransition(PartId),
    AddParameter {
        name: Box<str>,
        start: bool,
    },
    SetParameter {
        parameter: PartId,
        name: Box<str>,
        start: bool,
    },
    /// The transitions that wait for it stay and say so.
    RemoveParameter(PartId),
}

/// Take the part that `of` gives the identity `id` out of `items`.
fn take<T>(
    items: &mut Vec<T>,
    id: PartId,
    of: impl Fn(&T) -> PartId,
) -> Result<(), AnimationError> {
    let at = items.iter().position(|held| of(held) == id);
    items.remove(at.ok_or(AnimationError::Missing)?);
    Ok(())
}

impl Animation {
    /// Carry `edit` out and return the part it made, if it made one.
    pub fn apply(&mut self, edit: &AnimationEdit) -> Result<Option<PartId>, ContentError> {
        let mut next = self.clone();
        let made = next.change(edit).map_err(ContentError::Animation)?;
        next.admit().map_err(ContentError::Animation)?;
        *self = next;
        Ok(made)
    }

    fn change(&mut self, edit: &AnimationEdit) -> Result<Option<PartId>, AnimationError> {
        match edit {
            AnimationEdit::AddState { name, clip } => {
                let id = self.issue()?;
                self.states.push(AnimationState {
                    id,
                    name: name.clone(),
                    clip: clip.clone(),
                });
                return Ok(Some(id));
            }
            AnimationEdit::RenameState { state, name } => {
                self.state_mut(*state)?.name = name.clone();
            }
            AnimationEdit::SetClip { state, clip } => {
                self.state_mut(*state)?.clip = clip.clone();
            }
            AnimationEdit::DeleteState(state) => {
                if *state == self.entry {
                    return Err(AnimationError::Entry);
                }
                take(&mut self.states, *state, |held| held.id)?;
            }
            AnimationEdit::SetEntry(state) => {
                self.state(*state).ok_or(AnimationError::Missing)?;
                self.entry = *state;
            }
            AnimationEdit::Bind { class, player } => {
                self.class = *class;
                self.player = player.clone();
            }
            AnimationEdit::AddTransition(draft) => {
                self.check(*draft, None)?;
                let id = self.issue()?;
                self.transitions.push(draft.as_part(id));
                return Ok(Some(id));
            }
            AnimationEdit::SetTransition { transition, draft } => {
                let kept = self.transition(*transition).copied();
                let kept = kept.ok_or(AnimationError::Missing)?;
                self.check(*draft, Some(kept))?;
                let mut held = self.transitions.iter_mut();
                let held = held.find(|held| held.id == *transition);
                *held.ok_or(AnimationError::Missing)? = draft.as_part(*transition);
            }
            AnimationEdit::RemoveTransition(transition) => {
                take(&mut self.transitions, *transition, |held| held.id)?;
            }
            AnimationEdit::AddParameter { name, start } => {
                let id = self.issue()?;
                self.parameters.push(AnimationParameter {
                    id,
                    name: name.clone(),
                    start: *start,
                });
                return Ok(Some(id));
            }
            AnimationEdit::SetParameter {
                parameter,
                name,
                start,
            } => {
                let mut held = self.parameters.iter_mut();
                let held = held.find(|held| held.id == *parameter);
                let held = held.ok_or(AnimationError::Missing)?;
                held.name = name.clone();
                held.start = *start;
            }
            AnimationEdit::RemoveParameter(parameter) => {
                take(&mut self.parameters, *parameter, |held| held.id)?;
            }
        }
        Ok(None)
    }

    fn issue(&mut self) -> Result<PartId, AnimationError> {
        let next = self.issued.checked_add(1);
        self.issued = next.ok_or(AnimationError::Identity)?;
        Ok(PartId(self.issued))
    }

    fn state_mut(&mut self, id: PartId) -> Result<&mut AnimationState, AnimationError> {
        let found = self.states.iter_mut().find(|held| held.id == id);
        found.ok_or(AnimationError::Missing)
    }

    /// What `draft` names is there, or is what the transition already named.
    fn check(
        &self,
        draft: TransitionDraft,
        kept: Option<AnimationTransition>,
    ) -> Result<(), AnimationError> {
        let from = self.state(draft.from).is_some() || kept.is_some_and(|k| k.from == draft.from);
        let to = self.state(draft.to).is_some() || kept.is_some_and(|k| k.to == draft.to);
        let waits = match draft.condition {
            AnimationCondition::AtEnd => true,
            AnimationCondition::Parameter(id) => {
                self.parameter(id).is_some() || kept.is_some_and(|k| k.condition == draft.condition)
            }
        };
        (from && to && waits)
            .then_some(())
            .ok_or(AnimationError::Missing)
    }
}
