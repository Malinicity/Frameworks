//! Work queued for an entity: order, delay, budgets, bounds and teardown.

use crate::abilities::{Script, ability, small};
use crate::world::fixture::{Fail, Outcome, Rig, rig_with};
use gas_core::identity::EntityId;
use gas_core::signals::EventData;
use gas_core::world::{
    Command, CommandKind, CommandRecord, CommandStatus, DeliveryOrder, EntitySetup, Limits,
    Listener, Notice, QueueError, RemovalPolicy, World,
};
use std::cell::Cell;
use std::rc::Rc;

fn said(rig: &Rig) -> Result<Command, Fail> {
    Ok(Command::SelfEvent {
        tag: rig.tags.marked,
        magnitude: 1.0,
    })
}

fn settled(rig: &Rig) -> Vec<(u64, CommandKind, CommandStatus)> {
    rig.heard
        .0
        .borrow()
        .iter()
        .filter_map(|notice| match notice {
            Notice::CommandSettled(record) => Some((record.sequence, record.kind, record.status)),
            _ => None,
        })
        .collect()
}

#[test]
fn commands_run_in_the_order_they_arrived() -> Outcome {
    let mut rig = small()?;
    let handle = rig.give(ability(&Script::waiting()))?;
    let activate = Command::Activate {
        handle,
        context: Default::default(),
    };
    assert_eq!(rig.world.enqueue(rig.actor, activate), Ok(1));
    let event = said(&rig)?;
    assert_eq!(rig.world.enqueue(rig.actor, event), Ok(2));
    let remove = Command::Remove {
        handle,
        policy: RemovalPolicy::CancelImmediately,
    };
    assert_eq!(rig.world.enqueue(rig.actor, remove), Ok(3));
    assert_eq!(rig.world.pending_commands(rig.actor), 3);
    assert_eq!(rig.world.flush_commands(rig.actor), 3);
    assert_eq!(
        settled(&rig),
        [
            (1, CommandKind::Activate, CommandStatus::Succeeded),
            (2, CommandKind::SelfEvent, CommandStatus::Succeeded),
            (3, CommandKind::Remove, CommandStatus::Succeeded),
        ]
    );
    assert!(!rig.granted(handle));
    Ok(())
}

#[test]
fn a_delayed_head_blocks_only_the_strict_order() -> Outcome {
    for (order, ran) in [
        (DeliveryOrder::StrictFifo, 0),
        (DeliveryOrder::ReadyFirst, 1),
    ] {
        let mut rig = small()?;
        assert!(rig.world.set_delivery_order(rig.actor, order));
        let late = said(&rig)?;
        rig.world
            .enqueue_after(rig.actor, 1.0, late)
            .map_err(|_| Fail::Missing)?;
        let now = said(&rig)?;
        rig.world
            .enqueue(rig.actor, now)
            .map_err(|_| Fail::Missing)?;
        assert_eq!(rig.world.flush_commands(rig.actor), ran);
        rig.tick(1.0);
        assert_eq!(rig.world.pending_commands(rig.actor), 0);
    }
    Ok(())
}

/// Queues one more event for every event it hears, once.
struct Echo {
    command: Command,
    armed: Cell<bool>,
}

impl Listener for Echo {
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice) {
        if matches!(notice, Notice::GameplayEvent(_)) && self.armed.replace(false) {
            // The queue has room.
            let _queued = world.enqueue(entity, self.command.clone());
        }
    }
}

#[test]
fn work_queued_while_running_waits_for_the_next_flush() -> Outcome {
    let mut rig = small()?;
    let echo = Rc::new(Echo {
        command: said(&rig)?,
        armed: Cell::new(true),
    });
    rig.world.listen(rig.actor, echo).ok_or(Fail::Missing)?;
    let first = said(&rig)?;
    rig.world
        .enqueue(rig.actor, first)
        .map_err(|_| Fail::Missing)?;
    assert_eq!(rig.world.flush_commands(rig.actor), 1);
    assert_eq!(rig.world.pending_commands(rig.actor), 1);
    let parent = rig.world.recent_commands(rig.actor).count();
    assert_eq!(rig.world.flush_commands(rig.actor), 1);
    assert_eq!(
        rig.world
            .recent_commands(rig.actor)
            .nth(parent)
            .and_then(|record| record.parent),
        Some(1)
    );
    Ok(())
}

#[test]
fn a_frame_shares_its_budget_between_the_queues() -> Outcome {
    let mut rig = rig_with(Limits {
        entities: 8,
        ..Limits::default()
    })?;
    let mut all = vec![rig.actor];
    for _ in 0..5 {
        all.push(rig.world.spawn(&EntitySetup::default())?);
    }
    let event = Command::Event(EventData::new(rig.tags.marked));
    for &entity in &all {
        for _ in 0..100 {
            rig.world
                .enqueue(entity, event.clone())
                .map_err(|_| Fail::Missing)?;
        }
    }
    for &entity in &all {
        rig.world.advance(entity, 0.016, Some(1));
    }
    let ran: Vec<usize> = all
        .iter()
        .map(|&entity| 100 - rig.world.pending_commands(entity))
        .collect();
    assert_eq!(ran.iter().sum::<usize>(), 256);
    assert!(ran.iter().all(|&count| (42..=43).contains(&count)));
    Ok(())
}

#[test]
fn a_full_queue_refuses_and_the_trace_is_bounded() -> Outcome {
    let mut rig = rig_with(Limits {
        commands: 300,
        ..Limits::default()
    })?;
    let event = said(&rig)?;
    for _ in 0..300 {
        rig.world
            .enqueue(rig.actor, event.clone())
            .map_err(|_| Fail::Missing)?;
    }
    assert_eq!(
        rig.world.enqueue(rig.actor, event.clone()),
        Err(QueueError::Full)
    );
    let mut ran = 0;
    for _ in 0..5 {
        ran += rig.world.flush_commands(rig.actor);
    }
    assert_eq!(ran, 300);
    let records: Vec<&CommandRecord> = rig.world.recent_commands(rig.actor).collect();
    assert_eq!(records.len(), 256);
    assert_eq!(records.last().map(|record| record.sequence), Some(300));
    Ok(())
}

#[test]
fn a_queued_cancel_names_one_run() -> Outcome {
    let mut rig = small()?;
    let handle = rig.give(ability(&Script::waiting()))?;
    let activation = rig.start(handle)?;
    let cancel = Command::Cancel { handle, activation };
    rig.world
        .enqueue(rig.actor, cancel.clone())
        .map_err(|_| Fail::Missing)?;
    rig.world
        .enqueue(rig.actor, cancel)
        .map_err(|_| Fail::Missing)?;
    rig.world.flush_commands(rig.actor);
    assert_eq!(
        settled(&rig),
        [
            (1, CommandKind::Cancel, CommandStatus::Succeeded),
            (2, CommandKind::Cancel, CommandStatus::Refused),
        ]
    );
    Ok(())
}

#[test]
fn teardown_cancels_what_is_pending_in_sequence() -> Outcome {
    let mut rig = small()?;
    for _ in 0..2 {
        let event = said(&rig)?;
        rig.world
            .enqueue(rig.actor, event)
            .map_err(|_| Fail::Missing)?;
    }
    assert!(rig.world.reset(rig.actor).is_ok());
    assert_eq!(
        settled(&rig),
        [
            (1, CommandKind::SelfEvent, CommandStatus::Cancelled),
            (2, CommandKind::SelfEvent, CommandStatus::Cancelled),
        ]
    );
    assert_eq!(rig.world.pending_commands(rig.actor), 0);
    let event = said(&rig)?;
    assert!(rig.world.enqueue(rig.actor, event).is_ok());
    Ok(())
}
