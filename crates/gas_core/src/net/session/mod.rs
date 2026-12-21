//! One end of a game's network: the server's, or one client's.
//!
//! A session reads and writes the [`World`] it is handed, queues the packets
//! to send and notes what the game has to hear. It does no input or output.

mod activation;
mod batch;
mod cues;
mod intake;
mod receive;
mod requests;
mod settle;
mod states;

pub use requests::AimCheck;

use super::intents::{self, Intents};
use super::journal::Journal;
use super::stream::Streams;
use super::{
    Catalog, EffectNumbers, Message, MessageKind, NameTable, NetEntityId, NetNotice, NetRefusal,
    PeerId, Registry, ReplicationMode, Role, encode,
};
use crate::identity::{AbilityHandle, ActivationId, EntityId};
use crate::world::{AbilitySet, AbilitySetHandles, ListenerId, World};
use activation::{Ends, PeerRequests};
use batch::Gathering;
use receive::Replay;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// The peer a client speaks to.
pub const AUTHORITY_PEER: PeerId = 1;

/// A strict authority never reuses the number of an entity that left.
const MAX_STRICT_ENTITY_IDS: usize = 65_536;

/// A state a packet carries, to start over if the packet is lost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Carried {
    entity: NetEntityId,
    peer: PeerId,
    sequence: i64,
    ticket: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packet {
    /// The peer it is for; none is everybody.
    pub to: Option<PeerId>,
    pub bytes: Vec<u8>,
    carries: Vec<Carried>,
}

/// What carries packets between peers.
pub trait Transport {
    fn peers(&self) -> Vec<PeerId>;
    fn send(&mut self, packet: &[u8], to: PeerId) -> bool;
}

pub struct Session {
    role: Role,
    peer: PeerId,
    strict: bool,
    catalog: Catalog,
    names: Option<NameTable>,
    mode: ReplicationMode,
    registry: Registry,
    outbox: Vec<Packet>,
    notices: Vec<NetNotice>,
    /// The number of the last message that is not a state.
    sequence: i64,
    clock: u64,
    streams: Streams,
    numbers: EffectNumbers,
    replay: BTreeMap<PeerId, Replay>,
    gathering: Option<Gathering>,
    journal: Journal,
    intents: Intents,
    /// The last run number given to each entity.
    runs: BTreeMap<NetEntityId, i64>,
    requests: BTreeMap<PeerId, PeerRequests>,
    /// The activation behind each run of a client's request.
    bound: BTreeMap<(NetEntityId, i64), (AbilityHandle, ActivationId)>,
    ends: Rc<Ends>,
    listening: BTreeMap<NetEntityId, ListenerId>,
    retired: BTreeSet<NetEntityId>,
    remote_events: BTreeMap<String, f64>,
    aim_check: Option<AimCheck>,
}

impl Session {
    pub fn new(role: Role, peer: PeerId, catalog: Catalog) -> Self {
        Self {
            role,
            peer,
            strict: false,
            catalog,
            names: None,
            mode: ReplicationMode::Mixed,
            registry: Registry::default(),
            outbox: Vec::new(),
            notices: Vec::new(),
            sequence: 0,
            clock: 0,
            streams: Streams::default(),
            numbers: EffectNumbers::default(),
            replay: BTreeMap::new(),
            gathering: None,
            journal: Journal::default(),
            intents: Intents::default(),
            runs: BTreeMap::new(),
            requests: BTreeMap::new(),
            bound: BTreeMap::new(),
            ends: Rc::new(Ends::default()),
            listening: BTreeMap::new(),
            retired: BTreeSet::new(),
            remote_events: BTreeMap::new(),
            aim_check: None,
        }
    }

    /// The authority runs what clients ask for itself, and a client keeps
    /// each request until it is answered.
    pub fn strict(mut self) -> Self {
        self.strict = true;
        self
    }

    /// Names both ends share travel as numbers.
    pub fn with_names(mut self, names: NameTable) -> Self {
        self.names = Some(names);
        self
    }

    pub fn with_mode(mut self, mode: ReplicationMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn is_authority(&self) -> bool {
        self.role == Role::Authority
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// Bind `id` to an entity, owned by `owner`.
    pub fn attach(
        &mut self,
        world: &mut World,
        id: NetEntityId,
        entity: EntityId,
        owner: Option<PeerId>,
    ) -> bool {
        let full = self.retired.len() + self.registry.len() >= MAX_STRICT_ENTITY_IDS;
        if (self.strict && (full || self.retired.contains(&id)))
            || !world.contains(entity)
            || !self.registry.register(id, entity, owner, None)
        {
            return false;
        }
        if self.strict && self.is_authority() && !self.listening.contains_key(&id) {
            let listener = world.listen(entity, self.ends.clone());
            if let Some(listener) = listener {
                self.listening.insert(id, listener);
            }
        }
        true
    }

    pub fn detach(&mut self, world: &mut World, id: NetEntityId) {
        let Some(entity) = self.registry.entity(id) else {
            return;
        };
        if let Some(listener) = self.listening.remove(&id) {
            world.unlisten(entity, listener);
        }
        if self.strict {
            self.retired.insert(id);
        }
        self.drop_queued_states(id);
        self.registry.forget(id);
        self.streams.forget(id);
        self.runs.remove(&id);
        self.bound.retain(|(held, _), _| *held != id);
        self.intents.forget_entity(id);
        self.journal.forget_entity(id);
    }

    /// Give a loadout. A client is told what it has and may not give one.
    pub fn grant_set(
        &self,
        world: &mut World,
        id: NetEntityId,
        set: &AbilitySet,
        level_multiplier: f64,
    ) -> Result<AbilitySetHandles, NetRefusal> {
        if !self.is_authority() {
            return Err(NetRefusal::Policy);
        }
        let entity = self.registry.entity(id).ok_or(NetRefusal::UnknownEntity)?;
        world
            .grant_set(entity, set, level_multiplier)
            .ok_or(NetRefusal::Policy)
    }

    /// End the session, leaving no listener behind in the world.
    pub fn close(mut self, world: &mut World) {
        let ids: Vec<NetEntityId> = self.registry.ids().collect();
        for id in ids {
            self.detach(world, id);
        }
    }

    pub fn set_owner(&mut self, id: NetEntityId, owner: Option<PeerId>) -> bool {
        self.drop_queued_states(id);
        self.registry.set_owner(id, owner)
    }

    pub fn set_mode(&mut self, id: NetEntityId, mode: Option<ReplicationMode>) -> bool {
        self.drop_queued_states(id);
        self.registry.set_mode(id, mode)
    }

    /// What was read under other rules must not leave.
    fn drop_queued_states(&mut self, id: NetEntityId) {
        let mut lost = Vec::new();
        self.outbox.retain(|packet| {
            let stale = packet.carries.iter().any(|held| held.entity == id);
            if stale {
                lost.extend_from_slice(&packet.carries);
            }
            !stale
        });
        self.invalidate(&lost);
    }

    pub fn forget_peer(&mut self, world: &mut World, peer: PeerId) {
        self.replay.remove(&peer);
        self.requests.remove(&peer);
        self.streams.forget_peer(peer);
        if !self.is_authority() && peer == AUTHORITY_PEER {
            self.streams.reset();
            if self.strict {
                for intent in self.intents.drain() {
                    self.expire(world, &intent);
                }
            }
        }
    }

    /// The connection to the authority came back: ask for every state.
    pub fn reconnected(&mut self) {
        let ids: Vec<NetEntityId> = self.registry.ids().collect();
        for id in ids {
            self.request_reconciliation(id);
        }
    }

    /// Say again what was not answered and give up on what is late.
    pub fn poll(&mut self, world: &mut World, now_ms: u64) {
        self.clock = now_ms;
        self.report_ends();
        if self.strict && !self.is_authority() {
            for intent in self.intents.expired(now_ms) {
                self.expire(world, &intent);
            }
            let again = self.intents.retries(
                now_ms,
                super::stream::RETRY_MSEC,
                super::stream::POLL_BUDGET,
            );
            for request in again {
                self.send_up(request);
            }
        }
        self.poll_states(world);
    }

    /// Move the queued packets into `into`, for the caller to send.
    pub fn take_packets(&mut self, into: &mut Vec<Packet>) {
        into.append(&mut self.outbox);
    }

    /// Say that a packet did not leave.
    pub fn packet_lost(&mut self, packet: &Packet) {
        self.invalidate(&packet.carries);
        self.refused(None, None, NetRefusal::SendFailed);
    }

    /// Send every queued packet.
    pub fn flush(&mut self, transport: &mut dyn Transport) {
        for packet in std::mem::take(&mut self.outbox) {
            let recipients = match packet.to {
                Some(peer) => vec![peer],
                None => transport.peers(),
            };
            let mut sent = !recipients.is_empty();
            for peer in recipients {
                sent &= transport.send(&packet.bytes, peer);
            }
            if !sent {
                self.packet_lost(&packet);
            }
        }
    }

    pub fn take_notices(&mut self) -> Vec<NetNotice> {
        std::mem::take(&mut self.notices)
    }

    fn note(&mut self, notice: NetNotice) {
        self.notices.push(notice);
    }

    fn refused(
        &mut self,
        entity: Option<NetEntityId>,
        kind: Option<MessageKind>,
        reason: NetRefusal,
    ) {
        self.note(NetNotice::Refused {
            entity,
            kind,
            reason,
        });
    }

    fn send_up(&mut self, message: Message) -> bool {
        self.publish(message, Some(AUTHORITY_PEER)).is_ok()
    }

    /// Queue a message, or hold it for the batch being gathered.
    fn publish(&mut self, mut message: Message, to: Option<PeerId>) -> Result<(), NetRefusal> {
        let (entity, kind) = (message.entity, message.kind);
        if message.sequence == 0 {
            self.sequence += 1;
            message.sequence = self.sequence;
        }
        let made = self.queue(message, to);
        if let Err(reason) = made {
            self.refused(Some(entity), Some(kind), reason);
        }
        made
    }

    fn queue(&mut self, message: Message, to: Option<PeerId>) -> Result<(), NetRefusal> {
        if message.kind.is_state() && to.is_none() {
            return Err(NetRefusal::Policy);
        }
        let asks = message.kind == MessageKind::ActivationRequest;
        if self.strict && asks && !self.is_authority() && !self.lease(&message) {
            return Err(NetRefusal::Policy);
        }
        match self.gather(message, to) {
            Some(message) => {
                let carries = carried(&message, to);
                let mut bytes = Vec::new();
                encode(&message, self.names.as_ref(), &mut bytes)
                    .map_err(|_| NetRefusal::SendFailed)?;
                self.outbox.push(Packet { to, bytes, carries });
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Keep a strict client's request until it is answered.
    fn lease(&mut self, message: &Message) -> bool {
        if self.gathering.is_some() {
            return false;
        }
        let (Some(definition), Some(key)) = (message.definition, message.prediction) else {
            return false;
        };
        if key.peer != self.peer {
            return false;
        }
        if let Some(held) = self.intents.answered(message) {
            return held.entity == message.entity;
        }
        let ancestors = self
            .journal
            .chain(key)
            .filter(|value| *value != key.value.get())
            .collect();
        self.intents.admit(intents::Intent {
            entity: message.entity,
            definition,
            key,
            retry_at: self.clock + super::stream::RETRY_MSEC,
            deadline: self.clock + intents::TIMEOUT_MSEC,
            admitted_run: None,
            ancestors,
            prediction_reversed: false,
        })
    }
}

/// The states `message` carries to one peer.
fn carried(message: &Message, to: Option<PeerId>) -> Vec<Carried> {
    let Some(peer) = to else {
        return Vec::new();
    };
    let one = |message: &Message| {
        message.kind.is_state().then_some(Carried {
            entity: message.entity,
            peer,
            sequence: message.sequence,
            ticket: message.ticket,
        })
    };
    match &message.body {
        super::Body::Batch(batch) => batch.messages.iter().filter_map(one).collect(),
        _ => one(message).into_iter().collect(),
    }
}
