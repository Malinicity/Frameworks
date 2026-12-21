//! Several messages in one packet, and taking them together.

use super::{Session, carried};
use crate::net::state::MOST_TOTAL_ENTRIES;
use crate::net::{Batch, Body, Message, MessageKind, NetRefusal, PeerId, encode};
use crate::world::World;

/// The most messages held for one batch.
const MAX_GATHERED: usize = 256;

#[derive(Debug)]
pub(super) struct Gathering {
    depth: u32,
    atomic: bool,
    messages: Vec<(Option<PeerId>, Message)>,
    overflowed: bool,
}

fn sendable(messages: &[Message]) -> bool {
    let entries: usize = messages
        .iter()
        .map(|message| match &message.body {
            Body::State(state) => state.entry_count(),
            _ => 0,
        })
        .sum();
    messages.len() <= Batch::MOST_MESSAGES && entries <= MOST_TOTAL_ENTRIES
}

impl Session {
    /// Hold what is sent from now on, to send it together.
    pub fn begin_batch(&mut self, atomic: bool) {
        match &mut self.gathering {
            Some(held) => held.depth += 1,
            None => {
                self.gathering = Some(Gathering {
                    depth: 1,
                    atomic,
                    messages: Vec::new(),
                    overflowed: false,
                });
            }
        }
    }

    /// Close one `begin_batch`; the last one sends.
    pub fn end_batch(&mut self) -> Result<(), NetRefusal> {
        let held = self.gathering.as_mut().ok_or(NetRefusal::BatchEmpty)?;
        held.depth -= 1;
        if held.depth > 0 {
            return Ok(());
        }
        let held = self.gathering.take().ok_or(NetRefusal::BatchEmpty)?;
        if held.messages.is_empty() {
            return Err(NetRefusal::BatchEmpty);
        }
        let mut groups: Vec<(Option<PeerId>, Vec<Message>)> = Vec::new();
        for (to, message) in held.messages {
            match groups.iter_mut().find(|group| group.0 == to) {
                Some(group) => group.1.push(message),
                None => groups.push((to, vec![message])),
            }
        }
        let fits = !held.overflowed && groups.iter().all(|group| sendable(&group.1));
        let mut packets = Vec::new();
        let mut unsent = Vec::new();
        for (to, messages) in groups {
            let Some(entity) = messages.first().map(|first| first.entity) else {
                continue;
            };
            let mut wrapper = Message::new(MessageKind::Batch, entity);
            wrapper.body = Body::Batch(Batch {
                atomic: held.atomic,
                messages,
            });
            self.sequence += 1;
            wrapper.sequence = self.sequence;
            let carries = carried(&wrapper, to);
            let mut bytes = Vec::new();
            if !fits || encode(&wrapper, self.names.as_ref(), &mut bytes).is_err() {
                unsent.extend(carries);
                continue;
            }
            packets.push(super::Packet { to, bytes, carries });
        }
        let reason = if !fits {
            Some(NetRefusal::BatchTooLarge)
        } else if unsent.is_empty() {
            None
        } else {
            Some(NetRefusal::BatchMemberRefused)
        };
        match reason {
            Some(reason) => {
                unsent.extend(packets.iter().flat_map(|packet| packet.carries.clone()));
                self.invalidate(&unsent);
                self.refused(None, Some(MessageKind::Batch), reason);
                Err(reason)
            }
            None => {
                self.outbox.append(&mut packets);
                Ok(())
            }
        }
    }

    /// Hold `message` for the open batch, or hand it back to be sent now.
    pub(super) fn gather(&mut self, message: Message, to: Option<PeerId>) -> Option<Message> {
        use MessageKind as Kind;
        let reply = matches!(
            message.kind,
            Kind::ActivationConfirm
                | Kind::ActivationReject
                | Kind::ActivationFinished
                | Kind::ActivationCancelled
        );
        let alone = matches!(
            message.kind,
            Kind::Batch | Kind::StateResync | Kind::StateAck
        ) || message.ticket != 0
            || (self.strict && reply);
        let Some(held) = self.gathering.as_mut().filter(|_| !alone) else {
            return Some(message);
        };
        if held.messages.len() >= MAX_GATHERED {
            held.overflowed = true;
            self.invalidate(&carried(&message, to));
        } else {
            held.messages.push((to, message));
        }
        None
    }

    pub(super) fn honour_batch(
        &mut self,
        world: &mut World,
        message: &Message,
        from: PeerId,
    ) -> Result<(), NetRefusal> {
        let refused = Err(NetRefusal::BatchMemberRefused);
        let Body::Batch(batch) = &message.body else {
            return refused;
        };
        let readable = !batch.messages.is_empty() && sendable(&batch.messages);
        if !readable || !batch.messages.iter().all(|one| self.admits(one, from)) {
            return refused;
        }
        if !batch.atomic {
            let mut applied = false;
            for member in &batch.messages {
                let taken = self.admit(world, member, from);
                applied |= taken.is_ok();
            }
            return if applied { Ok(()) } else { refused };
        }
        match batch.messages.as_slice() {
            [member] => {
                if self.would_take(world, member, from).is_err() {
                    return refused;
                }
                self.admit(world, member, from)
            }
            members => self.take_states(world, members),
        }
    }
}
