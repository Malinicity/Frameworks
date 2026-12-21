//! The commands of one frame, shared between the queues with work.

use super::command::PER_QUEUE;
use super::{World, lend};
use crate::identity::EntityId;

/// Commands all queues run in one frame.
const PER_FRAME: usize = 256;

/// The commands all queues may still run this frame.
#[derive(Debug, Default)]
pub(super) struct CommandBudget {
    frame: Option<u64>,
    unreserved: usize,
    rotation: usize,
}

impl World {
    /// Share the frame between the queues that have work, one command each in
    /// turn, starting further along every frame.
    fn open_command_frame(&mut self, frame: u64) {
        self.command_budget.frame = Some(frame);
        let mut ready = lend(&mut self.scratch.demand);
        for (slot, held) in self.entities.iter_mut().enumerate() {
            let Some(held) = held else {
                continue;
            };
            held.commands.reserved = 0;
            held.commands.claimed = false;
            let demand = held.commands.demand();
            if demand > 0 {
                ready.push((slot, demand));
            }
        }
        let count = ready.len();
        let mut unreserved = PER_FRAME;
        if count > 0 {
            let start = self.command_budget.rotation % count;
            for round in 0..PER_QUEUE {
                let mut assigned = false;
                for offset in 0..count {
                    if unreserved == 0 {
                        break;
                    }
                    let Some(&(slot, demand)) = ready.get((start + offset) % count) else {
                        continue;
                    };
                    if demand <= round {
                        continue;
                    }
                    if let Some(held) = self.entities.get_mut(slot).and_then(Option::as_mut) {
                        held.commands.reserved += 1;
                        unreserved -= 1;
                        assigned = true;
                    }
                }
                if !assigned || unreserved == 0 {
                    break;
                }
            }
            self.command_budget.rotation = (start + (PER_FRAME % count).max(1)) % count;
        }
        self.command_budget.unreserved = unreserved;
        ready.clear();
        self.scratch.demand.push(ready);
    }

    pub(super) fn claim_commands(&mut self, entity: EntityId, frame: u64) -> usize {
        if self.command_budget.frame != Some(frame) {
            self.open_command_frame(frame);
        }
        let unreserved = self.command_budget.unreserved;
        let Some(commands) = self.commands_mut(entity) else {
            return 0;
        };
        if commands.claimed {
            return 0;
        }
        commands.claimed = true;
        let demand = commands.demand();
        let reserved = std::mem::take(&mut commands.reserved);
        let granted = reserved.min(demand);
        let returned = unreserved + reserved - granted;
        let extra = (demand - granted).min(returned);
        self.command_budget.unreserved = returned - extra;
        granted + extra
    }
}
