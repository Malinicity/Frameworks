//! A record of an entity taken and put back in a running engine.

use super::{GasProbe, apply, check, dash, health};
use crate::setup::STUNNED;
use gas_core::values::RandomSource;
use gas_godot::{AbilitySystemComponent, with_world};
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
        held &= rolls(&kept, &copy);
        held & check(
            "a_record_that_is_not_whole_changes_nothing",
            refused && same,
        )
    }
}

/// The world has one stream of rolls: what one component seeds another reads, a draw moves
/// it, and the state read gives the same draw again.
fn rolls(one: &Gd<AbilitySystemComponent>, other: &Gd<AbilitySystemComponent>) -> bool {
    let draw = || with_world(|world| world.random_stream().map(|stream| stream.randf()));
    // A state with its high bit set crosses the engine's signed integers.
    let seeded = one.bind().set_random_state(-7);
    let read = other.bind().get_random_state();
    let first = draw();
    let moved = other.bind().get_random_state() != read;
    let again = other.bind().set_random_state(read) && draw() == first;
    // A whole number of a range is drawn on the same stream, from either component.
    let held = other.bind().get_random_state();
    let drawn = one.bind().randi_range(2, 5);
    let ranged = (2..=5).contains(&drawn)
        && one.bind().set_random_state(held)
        && other.bind().randi_range(2, 5) == drawn
        && other.bind().get_random_state() != held;
    check(
        "rolls_are_seeded_read_and_put_back",
        seeded && read == -7 && matches!(first, Ok(Some(_))) && moved && again && ranged,
    )
}
