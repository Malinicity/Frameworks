//! Work queued for an entity, run in order and within a budget, with a
//! bounded record of what became of each.

use super::{ActivationContext, CancelReason, Notice, RemovalPolicy, World};
use crate::identity::{AbilityHandle, ActivationId, EntityId};
use crate::signals::{EventData, TargetData};
use crate::tags::TagId;
use std::collections::VecDeque;
use std::rc::Rc;

/// Commands one queue runs in one flush.
pub(super) const PER_QUEUE: usize = 64;
/// Records an entity keeps.
const RECORDS: usize = 256;

#[derive(Clone, Debug)]
pub enum Command {
    Activate {
        handle: AbilityHandle,
        context: ActivationContext,
    },
    Remove {
        handle: AbilityHandle,
        policy: RemovalPolicy,
    },
    /// Cancel one run, if it can be cancelled.
    Cancel {
        handle: AbilityHandle,
        activation: ActivationId,
    },
    /// An event an entity sends itself.
    SelfEvent {
        tag: TagId,
        magnitude: f64,
    },
    Event(EventData),
    /// An aim for one run that waits for it.
    TargetData {
        handle: AbilityHandle,
        activation: ActivationId,
        data: Rc<TargetData>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandKind {
    Activate,
    Remove,
    Cancel,
    SelfEvent,
    Event,
    TargetData,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeliveryOrder {
    /// A delayed command holds back the ones behind it.
    #[default]
    StrictFifo,
    /// Whatever is due runs, oldest first.
    ReadyFirst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandStatus {
    Succeeded,
    Refused,
    Cancelled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueError {
    /// The entity is gone or is being reset.
    Stale,
    /// The queue holds as many commands as were declared.
    Full,
    /// A number is not finite or a delay is negative.
    Invalid,
}

/// What became of one command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CommandRecord {
    pub sequence: u64,
    pub kind: CommandKind,
    pub status: CommandStatus,
    /// The run it started or named.
    pub activation: Option<ActivationId>,
    /// The command that was running when this one was queued.
    pub parent: Option<u64>,
    pub admitted_at: f64,
    pub settled_at: f64,
}

#[derive(Debug)]
struct Queued {
    sequence: u64,
    due: f64,
    /// As it was asked for, so that what is left of it is exact while no time passes.
    delay: f64,
    admitted_at: f64,
    parent: Option<u64>,
    command: Command,
}

/// A queue held still while a record is put back.
pub(super) struct Reserved {
    /// The number of the first saved command.
    first: u64,
    was_flushing: bool,
}

/// The queue of one entity.
#[derive(Debug, Default)]
pub(super) struct Commands {
    waiting: VecDeque<Queued>,
    records: VecDeque<CommandRecord>,
    order: DeliveryOrder,
    /// The entity's time, which delays are measured in.
    clock: f64,
    sequence: u64,
    executing: Option<u64>,
    /// Moves when what is pending is cancelled.
    epoch: u64,
    flushing: bool,
    /// Places kept for the saved commands a restore is still to put back.
    kept: usize,
    /// Its share of the current frame, and whether it took it.
    pub reserved: usize,
    pub claimed: bool,
}

impl Command {
    fn kind(&self) -> CommandKind {
        match self {
            Command::Activate { .. } => CommandKind::Activate,
            Command::Remove { .. } => CommandKind::Remove,
            Command::Cancel { .. } => CommandKind::Cancel,
            Command::SelfEvent { .. } => CommandKind::SelfEvent,
            Command::Event(_) => CommandKind::Event,
            Command::TargetData { .. } => CommandKind::TargetData,
        }
    }
}

impl Commands {
    /// Where the next command to run stands, among those up to `cutoff`.
    fn ready(&self, cutoff: u64) -> Option<usize> {
        let mut admitted = self
            .waiting
            .iter()
            .take_while(|queued| queued.sequence <= cutoff);
        match self.order {
            DeliveryOrder::StrictFifo => admitted
                .next()
                .filter(|queued| queued.due <= self.clock)
                .map(|_| 0),
            DeliveryOrder::ReadyFirst => admitted.position(|queued| queued.due <= self.clock),
        }
    }

    /// How many could run now, up to what one flush takes.
    pub(super) fn demand(&self) -> usize {
        let due = self.waiting.iter().map(|queued| queued.due <= self.clock);
        match self.order {
            DeliveryOrder::StrictFifo => due.take_while(|&due| due).take(PER_QUEUE).count(),
            DeliveryOrder::ReadyFirst => due.filter(|&due| due).take(PER_QUEUE).count(),
        }
    }

    pub(super) fn order(&self) -> DeliveryOrder {
        self.order
    }

    /// Each waiting command in order: its number, what is left of its delay, and itself.
    pub(super) fn pending(&self) -> impl ExactSizeIterator<Item = (u64, f64, &Command)> {
        self.waiting.iter().map(|queued| {
            let left = if queued.due <= self.clock {
                0.0
            } else {
                (queued.delay - (self.clock - queued.admitted_at)).max(0.0)
            };
            (queued.sequence, left, &queued.command)
        })
    }

    /// Whether a delay can be counted from now.
    pub(super) fn can_wait(&self, delay: f64) -> bool {
        (self.clock + delay).is_finite()
    }

    /// Hold the queue still, keeping the next numbers and `count` places for saved commands.
    pub(super) fn reserve(&mut self, order: DeliveryOrder, count: usize) -> Reserved {
        let reserved = Reserved {
            first: self.sequence + 1,
            was_flushing: self.flushing,
        };
        self.order = order;
        self.sequence += count as u64;
        self.kept = count;
        self.flushing = true;
        reserved
    }

    /// Put saved commands ahead of any queued meanwhile, and let the queue go.
    pub(super) fn put_back(&mut self, reserved: Reserved, saved: Vec<(f64, Command)>) {
        for (at, (delay, command)) in saved.into_iter().enumerate().rev() {
            self.waiting.push_front(Queued {
                sequence: reserved.first + at as u64,
                due: self.clock + delay,
                delay,
                admitted_at: self.clock,
                parent: None,
                command,
            });
        }
        self.kept = 0;
        self.flushing = reserved.was_flushing;
    }

    fn record(&mut self, record: CommandRecord) {
        if self.records.len() == RECORDS {
            self.records.pop_front();
        }
        self.records.push_back(record);
    }
}

impl World {
    pub(super) fn commands_mut(&mut self, entity: EntityId) -> Option<&mut Commands> {
        self.entity_mut(entity).map(|held| &mut held.commands)
    }

    /// Queue a command, answering with its place in the order.
    pub fn enqueue(&mut self, entity: EntityId, command: Command) -> Result<u64, QueueError> {
        self.enqueue_after(entity, 0.0, command)
    }

    /// Queue a command that is not due before `delay` seconds.
    pub fn enqueue_after(
        &mut self,
        entity: EntityId,
        delay: f64,
        command: Command,
    ) -> Result<u64, QueueError> {
        let limit = self.limits.commands as usize;
        if self.accepting(entity).is_none() {
            return Err(QueueError::Stale);
        }
        let commands = self.commands_mut(entity).ok_or(QueueError::Stale)?;
        let due = commands.clock + delay;
        let magnitude_is_finite = match &command {
            Command::SelfEvent { magnitude, .. } => magnitude.is_finite(),
            _ => true,
        };
        if !(delay >= 0.0 && due.is_finite() && magnitude_is_finite) {
            return Err(QueueError::Invalid);
        }
        if commands.waiting.len() + commands.kept >= limit {
            return Err(QueueError::Full);
        }
        commands.sequence += 1;
        let sequence = commands.sequence;
        commands.waiting.push_back(Queued {
            sequence,
            due,
            delay,
            admitted_at: commands.clock,
            parent: commands.executing,
            command,
        });
        Ok(sequence)
    }

    pub fn set_delivery_order(&mut self, entity: EntityId, order: DeliveryOrder) -> bool {
        match self.commands_mut(entity) {
            Some(commands) => {
                commands.order = order;
                true
            }
            None => false,
        }
    }

    pub fn pending_commands(&self, entity: EntityId) -> usize {
        self.entity(entity)
            .map_or(0, |held| held.commands.waiting.len())
    }

    /// What became of the last commands, the oldest first.
    pub fn recent_commands(&self, entity: EntityId) -> impl Iterator<Item = &CommandRecord> {
        self.entity(entity)
            .into_iter()
            .flat_map(|held| held.commands.records.iter())
    }

    /// Run what is due, as far as one queue may in one go. Commands queued
    /// meanwhile wait for the next flush.
    pub fn flush_commands(&mut self, entity: EntityId) -> usize {
        self.flush(entity, PER_QUEUE)
    }

    fn flush(&mut self, entity: EntityId, budget: usize) -> usize {
        if self.accepting(entity).is_none() {
            return 0;
        }
        let Some(commands) = self.commands_mut(entity) else {
            return 0;
        };
        if commands.flushing {
            return 0;
        }
        commands.flushing = true;
        let (epoch, cutoff) = (commands.epoch, commands.sequence);
        let count = commands.waiting.len().min(budget).min(PER_QUEUE);
        let mut executed = 0;
        while executed < count {
            let Some(commands) = self
                .commands_mut(entity)
                .filter(|commands| commands.epoch == epoch)
            else {
                break;
            };
            let Some(queued) = commands
                .ready(cutoff)
                .and_then(|position| commands.waiting.remove(position))
            else {
                break;
            };
            commands.executing = Some(queued.sequence);
            self.run_command(entity, queued);
            executed += 1;
        }
        if let Some(commands) = self.commands_mut(entity) {
            commands.flushing = false;
            commands.executing = None;
        }
        executed
    }

    fn run_command(&mut self, entity: EntityId, queued: Queued) {
        let kind = queued.command.kind();
        let mut activation = None;
        let succeeded = match queued.command {
            Command::Activate { handle, context } => {
                activation = self.try_activate(handle, context).ok();
                activation.is_some()
            }
            Command::Remove { handle, policy } => self.remove_ability(handle, policy).is_ok(),
            Command::Cancel {
                handle,
                activation: run,
            } => {
                activation = Some(run);
                self.is_cancellable(handle, run)
                    && self.finish(handle, run, true, CancelReason::Manual)
            }
            Command::SelfEvent { tag, magnitude } => {
                let mut event = EventData::new(tag);
                event.magnitude = magnitude;
                event.instigator = Some(entity);
                event.target = Some(entity);
                self.send_event(entity, event)
            }
            Command::Event(event) => self.send_event(entity, event),
            Command::TargetData {
                handle,
                activation: run,
                data,
            } => {
                activation = Some(run);
                self.submit_target_data(handle, run, &data)
            }
        };
        let status = if succeeded {
            CommandStatus::Succeeded
        } else {
            CommandStatus::Refused
        };
        let Some(commands) = self.commands_mut(entity) else {
            return;
        };
        let record = CommandRecord {
            sequence: queued.sequence,
            kind,
            status,
            activation,
            parent: queued.parent,
            admitted_at: queued.admitted_at,
            settled_at: commands.clock,
        };
        commands.record(record);
        self.emit(entity, Notice::CommandSettled(record));
    }

    /// Cancel everything pending, telling each in sequence.
    pub fn cancel_commands(&mut self, entity: EntityId) {
        let Some(commands) = self.commands_mut(entity) else {
            return;
        };
        commands.epoch += 1;
        let pending = std::mem::take(&mut commands.waiting);
        let settled_at = commands.clock;
        for queued in pending {
            let record = CommandRecord {
                sequence: queued.sequence,
                kind: queued.command.kind(),
                status: CommandStatus::Cancelled,
                activation: None,
                parent: queued.parent,
                admitted_at: queued.admitted_at,
                settled_at,
            };
            if let Some(commands) = self.commands_mut(entity) {
                commands.record(record);
            }
            self.emit(entity, Notice::CommandSettled(record));
        }
    }

    /// Move the clock of the queue and run what became due.
    pub(super) fn advance_commands(&mut self, entity: EntityId, delta: f64, frame: Option<u64>) {
        let Some(commands) = self.commands_mut(entity) else {
            return;
        };
        if (commands.clock + delta).is_finite() {
            commands.clock += delta;
        }
        if commands.waiting.is_empty() {
            return;
        }
        let budget = match frame {
            Some(frame) => self.claim_commands(entity, frame),
            None => PER_QUEUE,
        };
        if budget > 0 {
            self.flush(entity, budget);
        }
    }
}
