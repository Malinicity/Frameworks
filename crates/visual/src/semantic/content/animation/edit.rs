//! The commands on a state machine: each leaves it whole, or changes nothing.
//! None of them makes a part name what is not there.

use super::marks::renamed;
use super::{
    Animation, AnimationCurve, AnimationError, AnimationLayer, AnimationMotion, AnimationNotify,
    AnimationParameter, AnimationState, CurveKey, LayerWeight, ParameterValue, RootMotion,
    StateAlias, TransitionDraft,
};
use crate::graph::{Float, SymbolId};
use crate::semantic::content::{Clock, ContentError, PartId};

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
    /// Make the state play one clip.
    SetClip {
        state: PartId,
        clip: Box<str>,
    },
    /// Whether the machine is made without the state where its clips are not.
    SetOptional {
        state: PartId,
        optional: bool,
    },
    /// How fast a state plays, and the number parameter that multiplies it.
    SetSpeed {
        state: PartId,
        speed: Float,
        parameter: Option<PartId>,
    },
    /// The number parameter that says how fast the whole machine plays.
    SetSpeedParameter(Option<PartId>),
    /// What a state or a layer plays.
    SetMotion {
        part: PartId,
        motion: AnimationMotion,
    },
    /// The transitions that name it stay and say so; aliases stop standing for
    /// it.
    DeleteState(PartId),
    /// A state that stands for no other yet.
    AddAlias {
        name: Box<str>,
    },
    /// What an alias stands for.
    SetAlias {
        state: PartId,
        alias: StateAlias,
    },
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
        start: ParameterValue,
    },
    SetParameter {
        parameter: PartId,
        name: Box<str>,
        start: ParameterValue,
    },
    /// What uses it stays and says so.
    RemoveParameter(PartId),
    /// A layer on top: every track, its whole weight, with no clip yet.
    AddLayer {
        name: Box<str>,
    },
    SetLayer {
        layer: PartId,
        name: Box<str>,
        additive: bool,
        weight: LayerWeight,
        tracks: Vec<Box<str>>,
    },
    /// Whether a layer keeps time while unseen, and the branches it touches.
    TuneLayer {
        layer: PartId,
        sync: bool,
        branches: Vec<Box<str>>,
    },
    RemoveLayer(PartId),
    SetRootMotion(RootMotion),
    /// Which step of the engine moves the machine.
    SetClock(Clock),
    /// A notify at the start of a clip that a state or layer plays.
    AddNotify {
        part: PartId,
        clip: Box<str>,
        name: Box<str>,
    },
    SetNotify {
        notify: PartId,
        clip: Box<str>,
        name: Box<str>,
        time: Float,
    },
    RemoveNotify(PartId),
    /// A curve on a clip that a state or layer plays, with one key of zero.
    AddCurve {
        part: PartId,
        clip: Box<str>,
        name: Box<str>,
    },
    SetCurve {
        curve: PartId,
        clip: Box<str>,
        name: Box<str>,
        keys: Vec<CurveKey>,
    },
    RemoveCurve(PartId),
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
                let motion = AnimationMotion::Clip(clip.clone());
                let state = AnimationState::new(id, name.clone(), motion);
                self.states.push(state);
                return Ok(Some(id));
            }
            AnimationEdit::RenameState { state, name } => {
                self.state_mut(*state)?.name = name.clone();
            }
            AnimationEdit::SetClip { state, clip } => {
                self.state_mut(*state)?;
                self.set_motion(*state, &AnimationMotion::Clip(clip.clone()))?;
            }
            AnimationEdit::SetOptional { state, optional } => {
                self.state_mut(*state)?.optional = *optional;
            }
            AnimationEdit::SetSpeed {
                state,
                speed,
                parameter,
            } => {
                let kept = self.state(*state).ok_or(AnimationError::Missing)?;
                self.check_speed(*parameter, kept.speed_parameter)?;
                let held = self.state_mut(*state)?;
                held.speed = *speed;
                held.speed_parameter = *parameter;
            }
            AnimationEdit::SetSpeedParameter(parameter) => {
                self.check_speed(*parameter, self.speed_parameter)?;
                self.speed_parameter = *parameter;
            }
            AnimationEdit::SetMotion { part, motion } => self.set_motion(*part, motion)?,
            AnimationEdit::DeleteState(state) => {
                if *state == self.entry {
                    return Err(AnimationError::Entry);
                }
                take(&mut self.states, *state, |held| held.id)?;
                self.unmark(*state);
                for held in &mut self.states {
                    if let AnimationMotion::Alias(StateAlias::Of(states)) = &mut held.motion {
                        states.retain(|id| id != state);
                    }
                }
            }
            AnimationEdit::AddAlias { name } => {
                let id = self.issue()?;
                let motion = AnimationMotion::Alias(StateAlias::Of(Vec::new()));
                let state = AnimationState::new(id, name.clone(), motion);
                self.states.push(state);
                return Ok(Some(id));
            }
            AnimationEdit::SetAlias { state, alias } => {
                let held = self.state_mut(*state)?;
                if held.motion.alias().is_none() {
                    return Err(AnimationError::Alias);
                }
                held.motion = AnimationMotion::Alias(alias.clone());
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
                self.check(draft, None)?;
                let id = self.issue()?;
                self.transitions.push(draft.as_part(id));
                return Ok(Some(id));
            }
            AnimationEdit::SetTransition { transition, draft } => {
                let kept = self.transition(*transition);
                let kept = kept.ok_or(AnimationError::Missing)?;
                self.check(draft, Some(kept))?;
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
            AnimationEdit::AddLayer { name } => {
                let id = self.issue()?;
                self.layers.push(AnimationLayer {
                    id,
                    name: name.clone(),
                    motion: AnimationMotion::Clip("".into()),
                    additive: false,
                    weight: LayerWeight::Fixed(Float::ONE),
                    tracks: Vec::new(),
                    branches: Vec::new(),
                    sync: false,
                });
                return Ok(Some(id));
            }
            AnimationEdit::SetLayer {
                layer,
                name,
                additive,
                weight,
                tracks,
            } => {
                if let LayerWeight::Parameter(id) = *weight {
                    let kept = self.layer(*layer).map(|held| held.weight);
                    if !self.is_parameter(id, true) && kept != Some(*weight) {
                        return Err(AnimationError::Missing);
                    }
                }
                let mut held = self.layers.iter_mut();
                let held = held.find(|held| held.id == *layer);
                let held = held.ok_or(AnimationError::Missing)?;
                held.name = name.clone();
                held.additive = *additive;
                held.weight = *weight;
                held.tracks = tracks.clone();
            }
            AnimationEdit::TuneLayer {
                layer,
                sync,
                branches,
            } => {
                let mut held = self.layers.iter_mut();
                let held = held.find(|held| held.id == *layer);
                let held = held.ok_or(AnimationError::Missing)?;
                held.sync = *sync;
                held.branches = branches.clone();
            }
            AnimationEdit::RemoveLayer(layer) => {
                take(&mut self.layers, *layer, |held| held.id)?;
                self.unmark(*layer);
            }
            AnimationEdit::SetRootMotion(root) => self.root = root.clone(),
            AnimationEdit::SetClock(clock) => self.clock = *clock,
            AnimationEdit::AddNotify { part, clip, name } => {
                self.check_clip(*part, None, clip)?;
                let id = self.issue()?;
                self.notifies.push(AnimationNotify {
                    id,
                    part: *part,
                    clip: clip.clone(),
                    time: Float::ZERO,
                    name: name.clone(),
                });
                return Ok(Some(id));
            }
            AnimationEdit::SetNotify {
                notify,
                clip,
                name,
                time,
            } => {
                let kept = self.notify(*notify).ok_or(AnimationError::Missing)?;
                self.check_clip(kept.part, Some(&kept.clip), clip)?;
                let mut held = self.notifies.iter_mut();
                let held = held.find(|held| held.id == *notify);
                let held = held.ok_or(AnimationError::Missing)?;
                held.clip = clip.clone();
                held.name = name.clone();
                held.time = *time;
            }
            AnimationEdit::RemoveNotify(notify) => {
                take(&mut self.notifies, *notify, |held| held.id)?;
            }
            AnimationEdit::AddCurve { part, clip, name } => {
                self.check_clip(*part, None, clip)?;
                let id = self.issue()?;
                let start = CurveKey {
                    time: Float::ZERO,
                    value: Float::ZERO,
                };
                self.curves.push(AnimationCurve {
                    id,
                    part: *part,
                    clip: clip.clone(),
                    name: name.clone(),
                    keys: Vec::from([start]),
                });
                return Ok(Some(id));
            }
            AnimationEdit::SetCurve {
                curve,
                clip,
                name,
                keys,
            } => {
                let kept = self.curve(*curve).ok_or(AnimationError::Missing)?;
                self.check_clip(kept.part, Some(&kept.clip), clip)?;
                let mut held = self.curves.iter_mut();
                let held = held.find(|held| held.id == *curve);
                let held = held.ok_or(AnimationError::Missing)?;
                held.clip = clip.clone();
                held.name = name.clone();
                held.keys = keys.clone();
            }
            AnimationEdit::RemoveCurve(curve) => {
                take(&mut self.curves, *curve, |held| held.id)?;
            }
        }
        Ok(None)
    }

    /// A mark may stay on a clip that is no longer played, but not be moved to one.
    fn check_clip(
        &self,
        part: PartId,
        kept: Option<&str>,
        clip: &str,
    ) -> Result<(), AnimationError> {
        let known = kept == Some(clip) || self.plays(part, clip);
        known.then_some(()).ok_or(AnimationError::Missing)
    }

    fn issue(&mut self) -> Result<PartId, AnimationError> {
        let next = self.issued.checked_add(1);
        self.issued = next.ok_or(AnimationError::Identity)?;
        Ok(PartId(self.issued))
    }

    /// A speed may keep a parameter that is gone, but not be given one.
    fn check_speed(
        &self,
        given: Option<PartId>,
        kept: Option<PartId>,
    ) -> Result<(), AnimationError> {
        let known = given == kept || given.is_none_or(|id| self.is_parameter(id, true));
        known.then_some(()).ok_or(AnimationError::Missing)
    }

    fn state_mut(&mut self, id: PartId) -> Result<&mut AnimationState, AnimationError> {
        let found = self.states.iter_mut().find(|held| held.id == id);
        found.ok_or(AnimationError::Missing)
    }

    /// An axis may keep a parameter that is gone, but not be given one.
    fn set_motion(&mut self, part: PartId, motion: &AnimationMotion) -> Result<(), AnimationError> {
        let kept = self.motion(part).ok_or(AnimationError::Missing)?;
        // A state that plays does not turn into an alias, nor the other way.
        if kept.alias().is_some() || motion.alias().is_some() {
            return Err(AnimationError::Alias);
        }
        let kept: Vec<PartId> = kept.parameters().collect();
        let mut named = motion.parameters();
        let known = named.all(|id| self.is_parameter(id, true) || kept.contains(&id));
        if !known {
            return Err(AnimationError::Missing);
        }
        let states = self.states.iter_mut();
        let states = states.map(|held| (held.id, &mut held.motion));
        let layers = self.layers.iter_mut();
        let layers = layers.map(|held| (held.id, &mut held.motion));
        let mut held = states.chain(layers).filter(|(id, _)| *id == part);
        let (_, held) = held.next().ok_or(AnimationError::Missing)?;
        let moved = renamed(held, motion);
        *held = motion.clone();
        if let Some(moved) = moved {
            self.follow(part, moved);
        }
        Ok(())
    }
}
