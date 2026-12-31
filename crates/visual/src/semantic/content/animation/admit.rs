//! What a state machine may hold at all, whatever it still lacks.

use super::super::widget::{is_node_name, is_short};
use super::{
    Animation, AnimationError, AnimationMotion, AnimationState, AnimationTransition, BlendAxes,
    LayerWeight, MAX_ANIMATION_LAYERS, MAX_ANIMATION_PARAMETERS, MAX_ANIMATION_STATES,
    MAX_ANIMATION_TRANSITIONS, MAX_BLEND_POINTS, MAX_CROSSFADE, MAX_FILTER_TRACKS,
    MAX_GRID_DIVISIONS, MAX_PLAYER_PATH, ParameterValue, PartId, StateAlias,
};
use crate::semantic::valid_identifier;
use std::collections::BTreeSet;

/// The most things one transition waits for.
const MAX_TERMS: usize = 8;

/// Whether it waits for 1 to `MAX_TERMS` different things.
fn waits(held: &AnimationTransition) -> bool {
    let mut terms = held.when.iter().enumerate();
    let once = terms.all(|(at, term)| !held.when.iter().take(at).any(|before| before == term));
    !held.when.is_empty() && held.when.len() <= MAX_TERMS && once
}

/// An alias plays nothing, so it says no speed.
fn admit_speed(state: &AnimationState) -> Result<(), AnimationError> {
    let silent = state.motion.alias().is_none() || !state.is_paced();
    silent.then_some(()).ok_or(AnimationError::Alias)
}

fn ascending(ids: impl Iterator<Item = PartId>) -> bool {
    let mut last = PartId(0);
    let mut ids = ids;
    ids.all(|id| std::mem::replace(&mut last, id) < id)
}

/// Whether `path` can name a node or a track.
fn is_path(path: &str) -> bool {
    path.chars().count() <= MAX_PLAYER_PATH && !path.chars().any(char::is_control)
}

fn admit_motion(motion: &AnimationMotion) -> Result<(), AnimationError> {
    if !motion.clips().all(is_short) {
        return Err(AnimationError::Name);
    }
    let Some(space) = motion.space() else {
        return Ok(());
    };
    if space.points.len() > MAX_BLEND_POINTS {
        return Err(AnimationError::Size);
    }
    let [x, y] = space.axes.parameters();
    let mut places = BTreeSet::new();
    let apart = space.points.iter().all(|point| {
        let place = [point.x.get(), point.y.get()].map(|held| (held + 0.0).to_bits());
        places.insert(place)
    });
    let plane = matches!(space.axes, BlendAxes::Two(_));
    let level = plane || space.points.iter().all(|point| point.y.get() == 0.0);
    let shared = x.is_some() && x == y;
    let gridded = space.axis.iter().all(|held| {
        let length = held.high.get() - held.low.get();
        length > 0.0
            && length.is_finite()
            && (1..=MAX_GRID_DIVISIONS).contains(&held.divisions)
            && (0.0..=MAX_CROSSFADE).contains(&held.smoothing.get())
    });
    (apart && level && !shared && gridded)
        .then_some(())
        .ok_or(AnimationError::Space)
}

impl Animation {
    pub fn admit(&self) -> Result<(), AnimationError> {
        if self.states.is_empty()
            || self.states.len() > MAX_ANIMATION_STATES
            || self.transitions.len() > MAX_ANIMATION_TRANSITIONS
            || self.parameters.len() > MAX_ANIMATION_PARAMETERS
            || self.layers.len() > MAX_ANIMATION_LAYERS
        {
            return Err(AnimationError::Size);
        }
        if !is_path(&self.player) {
            return Err(AnimationError::Player);
        }
        self.admit_identities()?;
        self.admit_states()?;
        self.admit_layers()?;
        self.admit_root()?;
        self.admit_marks()?;
        self.admit_aliases()?;
        let joins = |held: &AnimationTransition| {
            held.from != held.to && (0.0..=MAX_CROSSFADE).contains(&held.fade.get()) && waits(held)
        };
        if !self.transitions.iter().all(joins) {
            return Err(AnimationError::Transition);
        }
        // Every instance starts somewhere, so the entry is in every machine.
        match self.state(self.entry) {
            Some(state) if !state.optional => Ok(()),
            _ => Err(AnimationError::Entry),
        }
    }

    fn admit_states(&self) -> Result<(), AnimationError> {
        let mut names = BTreeSet::new();
        for state in &self.states {
            if !is_node_name(&state.name) {
                return Err(AnimationError::Name);
            }
            admit_motion(&state.motion)?;
            admit_speed(state)?;
            // An alias plays no clip that could be missing.
            if state.optional && state.motion.alias().is_some() {
                return Err(AnimationError::Alias);
            }
            if !names.insert(&*state.name) {
                return Err(AnimationError::RepeatedName);
            }
        }
        let mut names = BTreeSet::new();
        for parameter in &self.parameters {
            if !valid_identifier(&parameter.name) {
                return Err(AnimationError::Name);
            }
            if !names.insert(&*parameter.name) {
                return Err(AnimationError::RepeatedName);
            }
        }
        Ok(())
    }

    fn admit_layers(&self) -> Result<(), AnimationError> {
        let mut names = BTreeSet::new();
        for layer in &self.layers {
            if layer.name.is_empty() || !is_short(&layer.name) {
                return Err(AnimationError::Name);
            }
            if !names.insert(&*layer.name) {
                return Err(AnimationError::RepeatedName);
            }
            admit_motion(&layer.motion)?;
            if layer.motion.alias().is_some() {
                return Err(AnimationError::Alias);
            }
            let weighed = match layer.weight {
                LayerWeight::Fixed(held) => (0.0..=1.0).contains(&held.get()),
                LayerWeight::Parameter(_) => true,
            };
            let mut tracks = BTreeSet::new();
            let named = layer.tracks.len() <= MAX_FILTER_TRACKS
                && layer
                    .tracks
                    .iter()
                    .all(|track| !track.is_empty() && is_path(track) && tracks.insert(&**track));
            let mut branches = BTreeSet::new();
            let bone = |branch: &str| {
                let parts = branch.rsplit_once(':');
                parts.is_some_and(|(skeleton, bone)| !skeleton.is_empty() && !bone.is_empty())
            };
            let branched = layer.branches.len() <= MAX_FILTER_TRACKS
                && layer
                    .branches
                    .iter()
                    .all(|branch| bone(branch) && is_path(branch) && branches.insert(&**branch));
            if !weighed || !named || !branched {
                return Err(AnimationError::Layer);
            }
        }
        Ok(())
    }

    /// An alias stands for states, each once; no transition leads to it and the
    /// machine does not start in it.
    fn admit_aliases(&self) -> Result<(), AnimationError> {
        let plain = |id: PartId| self.state(id).is_some_and(|s| s.motion.alias().is_none());
        let alias = |id: PartId| self.state(id).is_some_and(|s| s.motion.alias().is_some());
        let mut named = self.states.iter().filter_map(|held| held.motion.alias());
        let stands = named.all(|held| match held {
            StateAlias::Every => true,
            StateAlias::Of(states) => {
                let mut seen = BTreeSet::new();
                states.iter().all(|id| plain(*id) && seen.insert(*id))
            }
        });
        let led = self.transitions.iter().any(|held| alias(held.to));
        (stands && !led && !alias(self.entry))
            .then_some(())
            .ok_or(AnimationError::Alias)
    }

    fn admit_root(&self) -> Result<(), AnimationError> {
        let variable = |name: &str| name.is_empty() || valid_identifier(name);
        let held = &self.root;
        (is_path(&held.track) && variable(&held.position) && variable(&held.rotation))
            .then_some(())
            .ok_or(AnimationError::Root)
    }

    /// Every part has an identity of its own that was issued, and so has what a
    /// part names, so that none of them is ever given to something new.
    fn admit_identities(&self) -> Result<(), AnimationError> {
        let states = || self.states.iter().map(|held| held.id);
        let transitions = || self.transitions.iter().map(|held| held.id);
        let parameters = || self.parameters.iter().map(|held| held.id);
        let layers = || self.layers.iter().map(|held| held.id);
        let notifies = || self.notifies.iter().map(|held| held.id);
        let curves = || self.curves.iter().map(|held| held.id);
        let ordered = ascending(states())
            && ascending(transitions())
            && ascending(parameters())
            && ascending(layers())
            && ascending(notifies())
            && ascending(curves());
        let given = |id: PartId| id.0 != 0 && id.0 <= self.issued;
        let mut seen = BTreeSet::new();
        let mut own = states()
            .chain(transitions())
            .chain(parameters())
            .chain(layers())
            .chain(notifies())
            .chain(curves());
        let own = own.all(|id| given(id) && seen.insert(id));
        let joined = self.transitions.iter().flat_map(|held| {
            let waits = held.when.iter().filter_map(|term| term.parameter());
            let waits = waits.map(|(id, _)| id);
            [held.from, held.to].into_iter().chain(waits).map(Some)
        });
        let paces = self.states.iter().map(|held| held.speed_parameter);
        let paces = paces.chain([self.speed_parameter]);
        let stood = self.states.iter().filter_map(|held| held.motion.alias());
        let stood = stood.flat_map(|held| match held {
            StateAlias::Every => &[][..],
            StateAlias::Of(states) => states,
        });
        let placed = self.states.iter().flat_map(|held| held.motion.parameters());
        let layered = self.layers.iter().flat_map(|held| held.numbers());
        let parts = joined.chain(paces).flatten().chain(placed).chain(layered);
        let mut named = parts.chain(stood.copied());
        let named = named.all(given);
        (ordered && own && named)
            .then_some(())
            .ok_or(AnimationError::Identity)
    }

    /// Whether `id` is a parameter of the kind that `number` says.
    pub(super) fn is_parameter(&self, id: PartId, number: bool) -> bool {
        self.parameter(id)
            .is_some_and(|held| number == matches!(held.start, ParameterValue::Number(_)))
    }
}
