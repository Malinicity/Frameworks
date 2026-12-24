//! A record of an entity taken and put back in a running engine.

use super::{GasProbe, apply, check, dash, health};
use crate::setup::STUNNED;
use gas_godot::AbilitySystemComponent;
use godot::prelude::*;

fn turn(component: &mut Gd<AbilitySystemComponent>) -> bool {
    let spent = component.call("advance_turn", &[]);
    matches!(spent.try_to::<bool>(), Ok(true))
}

impl GasProbe {
    /// What one component saves, another takes back, and a record that is not
    /// whole is refused with the entity as it was.
    pub(crate) fn records(&self) -> bool {
        let mut kept = self.component("Keeper/AbilitySystemComponent");
        let mut copy = self.component("Copy/AbilitySystemComponent");
        apply(&kept, "Strike");
        apply(&kept, "Stance");
        let made =
            kept.bind().add_loose_tag(STUNNED.into()) && kept.bind().grant_ability("Dash".into());
        let spent = turn(&mut kept);
        let record = kept.bind().save_state();
        let saved = made && spent && !record.is_empty();
        let mut held = check("a_component_saves_its_entity", saved);
        let loaded = copy.bind().load_state(record.clone());
        let back = loaded
            && health(&copy) == Some(90.0)
            && copy.bind().has_tag(STUNNED.into())
            && copy.bind().has_ability("Dash".into())
            && copy.bind().has_effect("Stance".into())
            && copy
                .try_get_node_as::<dash::ProbeDash>("Abilities/Dash")
                .is_some();
        held &= check("a_save_is_put_back_on_another_component", back);
        let ended = turn(&mut copy) && !copy.bind().has_effect("Stance".into());
        held &= check("a_loaded_effect_keeps_the_turns_it_had_left", ended);
        let half = record.as_slice().get(..record.len() / 2);
        let refused = half.is_some_and(|half| !copy.bind().load_state(PackedByteArray::from(half)));
        let same = health(&copy) == Some(90.0) && copy.bind().has_ability("Dash".into());
        held & check(
            "a_record_that_is_not_whole_changes_nothing",
            refused && same,
        )
    }
}
