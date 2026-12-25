//! What a state machine of animations says that asks for a newer schema.

use crate::document::DocumentData;
use crate::semantic::{
    Animation, AnimationCondition, AnimationMotion, AnimationTransition, BlendAxis, BlendSync,
    Content,
};

impl DocumentData {
    /// Whether a state machine has an alias or compares a number.
    pub(super) fn uses_rules(&self) -> bool {
        let compares = |held: &AnimationTransition| {
            matches!(held.condition, AnimationCondition::Compare { .. })
        };
        let mut held = self.symbols.contents.iter().filter_map(Content::animation);
        held.any(|held| {
            held.states
                .iter()
                .any(|state| state.motion.alias().is_some())
                || held.transitions.iter().any(compares)
        })
    }

    /// Whether a state machine keys anything over its clips.
    pub(super) fn uses_marks(&self) -> bool {
        let mut held = self.symbols.contents.iter().filter_map(Content::animation);
        held.any(|held| !held.notifies.is_empty() || !held.curves.is_empty())
    }

    /// Whether a blend space has a grid, smoothing or sync, or a layer has sync
    /// or bone branches.
    pub(super) fn tunes_motions(&self) -> bool {
        let tuned = |motion: &AnimationMotion| {
            motion.space().is_some_and(|space| {
                let plain: [BlendAxis; 2] = Default::default();
                space.sync != BlendSync::Off || space.axis != plain
            })
        };
        let mut held = self.symbols.contents.iter().filter_map(Content::animation);
        held.any(|held| {
            held.states.iter().any(|state| tuned(&state.motion))
                || held
                    .layers
                    .iter()
                    .any(|layer| layer.sync || !layer.branches.is_empty() || tuned(&layer.motion))
        })
    }

    /// Whether a state machine says more than clips, flags and one machine.
    pub(super) fn uses_motions(&self) -> bool {
        let mut contents = self.symbols.contents.iter();
        contents.any(|held| held.animation().is_some_and(Animation::is_mixed))
    }
}
