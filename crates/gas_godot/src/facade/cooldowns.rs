//! The cooldown of an ability by its name: how much is left, and taking it away. A cooldown
//! is what the ability's cooldown tags are held by, so a change reaches every ability that
//! shares one of them.

use crate::AbilitySystemComponent;
use gas_core::world::{CooldownCut, CooldownState};
use godot::prelude::*;

impl AbilitySystemComponent {
    /// What the world says of the cooldown; nothing running for an ability not held.
    fn cooldown_of(&self, name: &StringName) -> CooldownState<()> {
        let mut state = CooldownState::default();
        self.with_ability(name, |world, handle| {
            state = world.cooldown_clock(handle);
            true
        });
        state
    }

    fn cut_cooldown(&self, name: &StringName, cut: CooldownCut) -> bool {
        self.with_ability(name, |world, handle| world.reduce_cooldown(handle, cut) > 0)
    }
}

#[godot_api(secondary)]
impl AbilitySystemComponent {
    /// Seconds left on the cooldown of the ability: 0 when no seconds are left, -1 when what
    /// holds it has no end. A cooldown counted in turns leaves no seconds.
    #[func]
    pub fn cooldown_remaining(&self, ability: StringName) -> f64 {
        let state = self.cooldown_of(&ability);
        if state.infinite {
            -1.0
        } else {
            state.seconds_remaining
        }
    }

    /// The whole length in seconds of the running cooldown the ability starts, 0 when none
    /// runs. Shortening it leaves this as it was.
    #[func]
    pub fn cooldown_duration(&self, ability: StringName) -> f64 {
        self.cooldown_of(&ability).duration
    }

    /// Turns left on the cooldown of the ability, 0 when no turns are left.
    #[func]
    pub fn cooldown_turns(&self, ability: StringName) -> i64 {
        i64::from(self.cooldown_of(&ability).turns_remaining)
    }

    /// Takes seconds off the running cooldown; one left with none ends at once. `false` when
    /// nothing was shortened.
    #[func]
    pub fn reduce_cooldown(&self, ability: StringName, seconds: f64) -> bool {
        self.cut_cooldown(&ability, CooldownCut::Seconds(seconds))
    }

    /// Takes turns off a running cooldown that counts turns.
    #[func]
    pub fn reduce_cooldown_turns(&self, ability: StringName, turns: i64) -> bool {
        u32::try_from(turns)
            .is_ok_and(|turns| self.cut_cooldown(&ability, CooldownCut::Turns(turns)))
    }

    /// Ends the cooldown of the ability now. `false` when no effect was removed.
    #[func]
    pub fn reset_cooldown(&self, ability: StringName) -> bool {
        self.with_ability(&ability, |world, handle| world.reset_cooldown(handle) > 0)
    }
}
