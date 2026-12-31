//! What is still to happen to an entity: the cues started by hand, the runs that are going and
//! the queued commands.

use super::load::{count, number};
use super::save;
use super::scholar::{
    AbilityRef, EffectRef, SavedContext, SavedCue, SavedEvent, SavedRun, Scholar,
};
use super::scribe::Scribe;
use super::{RestoreError, SaveError};
use crate::identity::{AbilityHandle, ActivationId, EffectHandle, EntityId};
use crate::signals::{EffectContext, EventData, TargetData};
use crate::tags::TagId;
use crate::world::{ActivationContext, Command, DeliveryOrder, RemovalPolicy, World};
use snapshot::SnapshotError;
use std::rc::Rc;

const ACTIVATE: u8 = 0;
const REMOVE: u8 = 1;
const SELF_EVENT: u8 = 2;
const EVENT: u8 = 3;
const CANCEL: u8 = 4;
const TARGET_DATA: u8 = 5;

/// A command whose handles are still places in the record.
pub(super) enum SavedCommand {
    Activate {
        ability: AbilityRef,
        effect: Option<SavedContext>,
        event: Option<SavedEvent>,
    },
    Remove {
        ability: AbilityRef,
        policy: RemovalPolicy,
    },
    SelfEvent {
        tag: TagId,
        magnitude: f64,
    },
    Event(SavedEvent),
    /// The two that name a saved run by its place.
    Cancel {
        run: usize,
    },
    TargetData {
        run: usize,
        data: Rc<TargetData>,
    },
}

/// The queue of a record, each command with what is left of its delay.
pub(super) struct SavedQueue {
    pub order: DeliveryOrder,
    pub commands: Vec<(f64, SavedCommand)>,
}

/// The handles the saved effects and abilities have now, in the order of the record.
pub(super) struct Placed {
    pub effects: Vec<Option<EffectHandle>>,
    pub abilities: Vec<Option<AbilityHandle>>,
    /// None for a run of a removed ability, which did not come back.
    pub runs: Vec<Option<(AbilityHandle, ActivationId)>>,
}

fn write_command(scribe: &mut Scribe<'_>, command: &Command) -> Result<(), SaveError> {
    match command {
        Command::Activate { handle, context } => {
            let ActivationContext { effect, event } = context;
            scribe.writer.u8(ACTIVATE);
            scribe.ability(*handle)?;
            scribe.context(effect.as_ref())?;
            scribe.writer.bool(event.is_some());
            match event {
                Some(event) => scribe.event(event),
                None => Ok(()),
            }
        }
        Command::Remove { handle, policy } => {
            scribe.writer.u8(REMOVE);
            scribe.ability(*handle)?;
            scribe.writer.bool(*policy == RemovalPolicy::AfterActiveEnd);
            Ok(())
        }
        Command::SelfEvent { tag, magnitude } => {
            scribe.writer.u8(SELF_EVENT);
            scribe.name(*tag)?;
            scribe.finite(*magnitude)
        }
        Command::Event(event) => {
            scribe.writer.u8(EVENT);
            scribe.event(event)
        }
        Command::Cancel { handle, activation } => {
            scribe.writer.u8(CANCEL);
            scribe.run(*handle, *activation)
        }
        Command::TargetData {
            handle,
            activation,
            data,
        } => {
            scribe.writer.u8(TARGET_DATA);
            scribe.run(*handle, *activation)?;
            scribe.target(data)
        }
    }
}

/// None for a command of a removed tag.
fn read_command(scholar: &mut Scholar<'_, '_>) -> Result<Option<SavedCommand>, RestoreError> {
    Ok(Some(match scholar.reader.u8()? {
        ACTIVATE => {
            let ability = scholar.ability()?;
            let effect = scholar.context()?;
            let event = if scholar.reader.bool()? {
                let Some(event) = scholar.event()? else {
                    return Ok(None);
                };
                Some(event)
            } else {
                None
            };
            SavedCommand::Activate {
                ability,
                effect,
                event,
            }
        }
        REMOVE => SavedCommand::Remove {
            ability: scholar.ability()?,
            policy: if scholar.reader.bool()? {
                RemovalPolicy::AfterActiveEnd
            } else {
                RemovalPolicy::CancelImmediately
            },
        },
        SELF_EVENT => {
            let tag = scholar.name()?;
            let magnitude = number(scholar.reader)?;
            return Ok(tag.map(|tag| SavedCommand::SelfEvent { tag, magnitude }));
        }
        EVENT => return Ok(scholar.event()?.map(SavedCommand::Event)),
        CANCEL => SavedCommand::Cancel {
            run: scholar.run()?,
        },
        TARGET_DATA => SavedCommand::TargetData {
            run: scholar.run()?,
            data: Rc::new(scholar.target()?),
        },
        _ => return Err(SnapshotError::Invalid.into()),
    }))
}

impl World {
    /// The cues started by hand, then the runs, then the queue.
    pub(super) fn write_pending(&self, scribe: &mut Scribe<'_>) -> Result<(), SaveError> {
        let cues: Vec<_> = self.added_cues(scribe.entity).collect();
        save::count(scribe.writer, cues.len())?;
        for (handle, params) in cues {
            scribe.unsaved = SaveError::UnsavedCue(handle);
            scribe.cue(params)?;
        }
        self.write_runs(scribe)?;
        let commands = &scribe.held.commands;
        scribe
            .writer
            .u8(u8::from(commands.order() == DeliveryOrder::ReadyFirst));
        save::count(scribe.writer, commands.pending().len())?;
        for (sequence, delay, command) in commands.pending() {
            scribe.unsaved = SaveError::UnsavedCommand(sequence);
            scribe.finite(delay)?;
            write_command(scribe, command)?;
        }
        Ok(())
    }

    pub(super) fn read_pending(
        scholar: &mut Scholar<'_, '_>,
    ) -> Result<(Vec<SavedCue>, Vec<SavedRun>, SavedQueue), RestoreError> {
        let mut cues = Vec::new();
        for _ in 0..count(scholar.reader)? {
            cues.extend(scholar.cue()?);
        }
        let runs = Self::read_runs(scholar)?;
        scholar.runs = runs.len();
        let order = if scholar.reader.bool()? {
            DeliveryOrder::ReadyFirst
        } else {
            DeliveryOrder::StrictFifo
        };
        let mut commands = Vec::new();
        for _ in 0..count(scholar.reader)? {
            let delay = number(scholar.reader)?;
            if delay < 0.0 {
                return Err(SnapshotError::Invalid.into());
            }
            let command = read_command(scholar)?;
            commands.extend(command.map(|command| (delay, command)));
        }
        Ok((cues, runs, SavedQueue { order, commands }))
    }

    /// The handle of a saved ability now. One that names nothing if it is not there.
    pub(super) fn placed_ability(
        &mut self,
        entity: EntityId,
        saved: AbilityRef,
        placed: &Placed,
    ) -> Option<AbilityHandle> {
        let found = match saved {
            AbilityRef::Gone | AbilityRef::Lapsed => None,
            AbilityRef::Direct(at) => placed.abilities.get(at).copied().flatten(),
            AbilityRef::Granted(effect, at) => placed
                .effects
                .get(effect)
                .copied()
                .flatten()
                .and_then(|effect| self.effect(effect))
                .and_then(|active| active.granted_abilities().nth(at)),
        };
        found.or_else(|| self.entity_mut(entity)?.handles.ability())
    }

    pub(super) fn placed_context(
        &mut self,
        entity: EntityId,
        saved: Option<SavedContext>,
        placed: &Placed,
    ) -> Option<EffectContext> {
        let SavedContext {
            mut context,
            ability,
        } = saved?;
        context.ability = ability.and_then(|ability| self.placed_ability(entity, ability, placed));
        Some(context)
    }

    pub(super) fn placed_event(
        &mut self,
        entity: EntityId,
        saved: SavedEvent,
        placed: &Placed,
    ) -> EventData {
        let SavedEvent { mut event, context } = saved;
        event.context = self.placed_context(entity, context, placed);
        event
    }

    /// `None` for a command of a run that did not come back, or for an entity that issues no
    /// more handles.
    pub(super) fn placed_command(
        &mut self,
        entity: EntityId,
        saved: SavedCommand,
        placed: &Placed,
    ) -> Option<Command> {
        Some(match saved {
            SavedCommand::Activate {
                ability,
                effect,
                event,
            } => Command::Activate {
                handle: self.placed_ability(entity, ability, placed)?,
                context: ActivationContext {
                    effect: self.placed_context(entity, effect, placed),
                    event: event.map(|event| Rc::new(self.placed_event(entity, event, placed))),
                },
            },
            SavedCommand::Remove { ability, policy } => Command::Remove {
                handle: self.placed_ability(entity, ability, placed)?,
                policy,
            },
            SavedCommand::SelfEvent { tag, magnitude } => Command::SelfEvent { tag, magnitude },
            SavedCommand::Event(event) => Command::Event(self.placed_event(entity, event, placed)),
            SavedCommand::Cancel { run } => {
                let (handle, activation) = placed.runs.get(run).copied().flatten()?;
                Command::Cancel { handle, activation }
            }
            SavedCommand::TargetData { run, data } => {
                let (handle, activation) = placed.runs.get(run).copied().flatten()?;
                Command::TargetData {
                    handle,
                    activation,
                    data,
                }
            }
        })
    }

    pub(super) fn place_cue(
        &mut self,
        entity: EntityId,
        saved: SavedCue,
        placed: &Placed,
        run: Option<(AbilityHandle, ActivationId)>,
    ) {
        let SavedCue { mut params, effect } = saved;
        params.effect = effect.and_then(|effect| {
            let found = match effect {
                EffectRef::Gone => None,
                EffectRef::Kept(at) => placed.effects.get(at).copied().flatten(),
            };
            found.or_else(|| self.entity_mut(entity)?.handles.effect())
        });
        self.put_back_cue(entity, params, run);
    }
}
