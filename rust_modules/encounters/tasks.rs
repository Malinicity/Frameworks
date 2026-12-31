//! The game tasks of the tree: movement. Attacks are the tree's own `do ability`.

use godot::prelude::*;

use super::adapter::{EnemyAdapter, Me};

pub struct Task {
    name: String,
}

impl Task {
    pub fn new(name: String) -> Self {
        Self { name }
    }
}

impl EnemyAdapter {
    pub(super) fn work(&mut self, me: &Me) {
        let Some(task) = self.task.take() else {
            return;
        };
        // A task of a state that was left is over.
        let waiting = me
            .call_brain("pending_tasks", &[])
            .try_to::<PackedStringArray>();
        if !waiting.is_ok_and(|names| names.as_slice().iter().any(|n| n.to_string() == task.name)) {
            halt(me);
            return;
        }
        // A walking task lasts while its state does; the state's own wait ends it.
        match task.name.as_str() {
            "approach" => {
                if let Some(player) = self.player() {
                    walk(me, player.position());
                }
            }
            "move_spot" => {
                if let Some(spot) = me.place("Spot") {
                    walk(me, spot);
                }
            }
            _ => halt(me),
        }
        self.task = Some(task);
    }
}

fn walk(me: &Me, to: Vector3) {
    me.actor.clone().bind_mut().move_to(to);
}

fn halt(me: &Me) {
    me.actor.clone().bind_mut().move_toward(Vector3::ZERO);
}
