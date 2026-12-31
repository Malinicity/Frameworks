//! What the abilities of an actor do only for a spell of the `Spell` table.

use godot::prelude::*;

use super::super::actor::CombatActor;
use super::super::data::Motion;
use super::super::strikes::spells;

/// The motion of an action: of its `Spell` row, else of its `ActionMotion` row.
pub(super) fn motion_of(name: &str, level: u8) -> Option<Motion> {
    match spells::spell(name) {
        Some(_) => spells::motion(name, level),
        None => Motion::new(name, level),
    }
}

#[godot_api(secondary)]
impl CombatActor {
    /// The auras of the player.
    #[func]
    fn arm_spells(&mut self) {
        let Some(parts) = self.parts.clone() else {
            return;
        };
        if !parts.asc.has_tag("Faction.Player") {
            return;
        }
        spells::wear(&parts.body, &self.looks());
    }
}

impl CombatActor {
    /// The last tick of a beam that ends while its caster still stands.
    pub(super) fn close_channel(&self) {
        let Some(parts) = self.parts.as_ref() else {
            return;
        };
        if !self.alive() || parts.asc.has_tag("State.Stunned") {
            return;
        }
        if let (Some(channel), Some((blow, _))) = (spells::channel(&parts.body), self.blow()) {
            channel.bind().tick(&blow.closing());
        }
    }

    /// The next shard, or a tick of the channel.
    pub(super) fn spell_pulse(&mut self) {
        let Some((blow, under)) = self.blow() else {
            return;
        };
        let looks = self.looks();
        let Some(running) = self.running.as_mut() else {
            return;
        };
        let Some(row) = spells::spell(&running.name) else {
            return;
        };
        if row.tick_seconds > 0.0 {
            if let Some(channel) = self.parts.as_ref().and_then(|held| spells::channel(&held.body)) {
                channel.bind().tick(&blow);
            }
            return;
        }
        let Ok(most) = usize::try_from(blow.motion.count()) else {
            return;
        };
        let (index, center) = (running.shards, running.point);
        running.shards += 1;
        if index < most {
            spells::shard(blow, &looks, &under, center, index);
        }
        // The run ends with its last shard.
        if index + 1 >= most
            && let Some(parts) = self.parts.as_ref()
        {
            parts.asc.cancel(&running.name);
        }
    }
}
