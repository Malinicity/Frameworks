//! The network of a game: one core [`Session`] on the one world, carried by a
//! `SceneMultiplayer`. The game opens it; a component binds to a net id; each
//! frame of the tree pumps it.

mod held;
mod inbox;
mod said;
mod trace;
mod transport;

pub use trace::{Span, Way};

use crate::report::report;
use crate::{AbilitySystemComponent, library, with_world};
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::net::Transport;
use gas_core::net::{NetEntityId, NetNotice, PeerId, Role, Session, Start, start_for};
use gas_core::world::World;
use godot::classes::multiplayer_peer::ConnectionStatus;
use godot::classes::{ENetMultiplayerPeer, SceneMultiplayer};
use godot::global::Error;
use godot::prelude::*;
use held::Where;
use inbox::Event;
use said::Said;
use std::collections::{BTreeMap, VecDeque};
use transport::Carrier;

struct Net {
    session: Session,
    carrier: Carrier,
    /// Tells this network from one opened while it is out at work.
    opening: u64,
    /// When the authority next tells its peers what changed.
    next_publish: u64,
    /// What the game has not taken yet, the oldest first.
    heard: VecDeque<NetNotice>,
    /// The node of each net entity, and the answers its signals have to say.
    nodes: BTreeMap<NetEntityId, InstanceId>,
    said: Vec<Said>,
    /// The node that opened the wire, told of the peers that join.
    opener: Option<InstanceId>,
}

/// How often the authority tells each ready peer what changed, in milliseconds.
const PUBLISH_MSEC: u64 = 50;
/// The most notices kept for a game that does not take them.
const HEARD: usize = 256;
const AUTHORITY_PEER: PeerId = 1;

/// Carry `session` over `api`. With `sessions`, peers prove themselves before
/// the game hears them. Whether it opened; an open network stays.
pub fn open(session: Session, api: Gd<SceneMultiplayer>, sessions: bool) -> bool {
    if carrying() {
        return false;
    }
    let mut carrier = Carrier::bind(api, sessions);
    carrier.hello();
    held::put(Net {
        session,
        carrier,
        opening: 0,
        next_publish: 0,
        heard: VecDeque::new(),
        nodes: BTreeMap::new(),
        said: Vec::new(),
        opener: None,
    });
    true
}

/// Close the session and let go of the carrier. Asked from inside its work, it
/// is closed for every later call and let go of when the work ends.
pub fn close() {
    held::close();
}

/// Work with the session and the world. None when no network is open or it is
/// at work already.
pub fn with_net<R>(work: impl FnOnce(&mut Session, &mut World) -> R) -> Option<R> {
    let mut net = held::take()?;
    held::remember(&net.session);
    let done = with_world(|world| work(&mut net.session, world)).ok();
    held::give_back(net);
    done
}

/// The last packets sent and received, newest first. Empty with no network.
pub fn recent_traffic() -> Vec<Span> {
    let mut spans = Vec::new();
    held::here(|net| spans = net.carrier.trace.recent());
    spans
}

/// What the game has to hear of the network since the last call.
pub fn take_notices() -> Vec<NetNotice> {
    let mut heard = Vec::new();
    held::here(|net| {
        keep(net);
        heard.extend(net.heard.drain(..));
    });
    heard
}

/// Take what the session noted: kept for the game, and the answers for the
/// signals of the nodes that asked.
fn keep(net: &mut Net) {
    for notice in net.session.take_notices() {
        match &notice {
            NetNotice::ActivationAnswered {
                entity, accepted, ..
            } => net.tell(*entity, |node| Said::Answered(node, *accepted)),
            NetNotice::ActivationTimedOut { entity, .. } => {
                net.tell(*entity, |node| Said::Answered(node, false));
            }
            NetNotice::ActivationRequested {
                entity, definition, ..
            } => net.tell(*entity, |node| Said::Requested(node, *entity, *definition)),
            _ => {}
        }
        if net.heard.len() >= HEARD {
            net.heard.pop_front();
        }
        net.heard.push_back(notice);
    }
}

/// Carry a session over an ENet `peer` on the game's `api`, that of `node`.
fn carry(
    node: &Gd<Node>,
    mut api: Gd<SceneMultiplayer>,
    peer: &Gd<ENetMultiplayerPeer>,
    role: Role,
    me: PeerId,
) -> bool {
    let Some(catalog) = library().map(|held| held.catalog().clone()) else {
        report(&["GAS_Core: no world is installed to carry over a network."]);
        return false;
    };
    transport::lay(&mut api, peer);
    if !open(Session::new(role, me, catalog), api, true) {
        return false;
    }
    let opener = node.instance_id();
    held::here(|net| net.opener = Some(opener));
    true
}

/// Whether a network is open, or at work.
fn carrying() -> bool {
    !matches!(held::whereabouts(), Where::Closed)
}

/// Serve on `port` and be the authority.
pub fn host(node: &Gd<Node>, port: i64) -> bool {
    let Ok(port) = i32::try_from(port) else {
        return false;
    };
    if carrying() {
        return false;
    }
    let Some(api) = transport::free_api(node) else {
        return false;
    };
    let mut peer = ENetMultiplayerPeer::new_gd();
    peer.create_server(port) == Error::OK
        && carry(node, api, &peer, Role::Authority, AUTHORITY_PEER)
}

/// Join the authority at `address` and `port` as a replica.
pub fn join(node: &Gd<Node>, address: &str, port: i64) -> bool {
    let Ok(port) = i32::try_from(port) else {
        return false;
    };
    if carrying() {
        return false;
    }
    let Some(api) = transport::free_api(node) else {
        return false;
    };
    let mut peer = ENetMultiplayerPeer::new_gd();
    if peer.create_client(address, port) != Error::OK
        || peer.get_connection_status() == ConnectionStatus::DISCONNECTED
    {
        return false;
    }
    let me = i64::from(peer.get_unique_id());
    carry(node, api, &peer, Role::Client, me)
}

/// What activating `handle` does from this end: run here, asked of the
/// authority, or refused.
pub(crate) fn start(entity: EntityId, handle: AbilityHandle) -> Start {
    match held::whereabouts() {
        Where::Closed => return Start::RunNow,
        Where::Out { authority } => return start_while_out(entity, handle, authority),
        Where::Here => {}
    }
    let decided = with_net(|session, world| {
        let Some(id) = session.registry().id_of(entity) else {
            return Start::RunNow;
        };
        let definition = world.ability(handle).and_then(|held| held.definition.id);
        match definition {
            Some(definition) => session.start(world, id, definition),
            None => Start::Refused,
        }
    });
    match decided {
        Some(decided) => decided,
        None => Start::Refused,
    }
}

/// Asked from inside the network's own work, the session cannot be asked
/// anything. The authority runs what it is asked, and any end what is local or
/// not on the network; the rest would have to be sent, and is refused.
fn start_while_out(entity: EntityId, handle: AbilityHandle, authority: bool) -> Start {
    if authority || !held::knew(entity) {
        return Start::RunNow;
    }
    let policy = with_world(|world| {
        let held = world.ability(handle);
        held.map(|held| held.definition.net_execution_policy)
    });
    match policy {
        Ok(Some(policy)) if start_for(false, policy) == Start::RunNow => Start::RunNow,
        _ => Start::Refused,
    }
}

/// Make a component the node of net entity `id`.
pub fn bind(component: &Gd<AbilitySystemComponent>, id: i64, owner: Option<PeerId>) -> bool {
    let entity = component.bind().entity();
    attach(entity, component.instance_id(), id, owner)
}

pub(crate) fn attach(
    entity: Option<EntityId>,
    node: InstanceId,
    id: i64,
    owner: Option<PeerId>,
) -> bool {
    let (Some(entity), Some(id)) = (entity, NetEntityId::new(id)) else {
        return false;
    };
    let bound = with_net(|session, world| {
        if session.registry().id_of(entity) == Some(id) {
            session.set_owner(id, owner)
        } else {
            session.attach(world, id, entity, owner)
        }
    });
    if bound != Some(true) {
        return false;
    }
    held::here(|net| net.nodes.insert(id, node));
    true
}

pub fn unbind(component: &Gd<AbilitySystemComponent>) {
    let Some(entity) = component.bind().entity() else {
        return;
    };
    with_net(|session, world| {
        if let Some(id) = session.registry().id_of(entity) {
            session.detach(world, id);
        }
    });
}

impl Net {
    fn tell(&mut self, entity: NetEntityId, said: impl FnOnce(InstanceId) -> Said) {
        if let Some(node) = self.nodes.get(&entity) {
            self.said.push(said(*node));
        }
    }
}

/// Once a frame of the tree: hear what arrived, say what is due, send what is
/// queued.
pub(crate) fn pump() {
    let Some(mut net) = held::take() else {
        return;
    };
    run(&mut net);
    keep(&mut net);
    let said = std::mem::take(&mut net.said);
    // Closed during the work: what it had left to say goes with it.
    if !held::give_back(net) {
        return;
    }
    // Said with the network free: a handler may ask it again.
    for one in said {
        one.emit();
    }
}

fn run(net: &mut Net) {
    let events = net.carrier.take_events();
    let now = net.carrier.now();
    let Net {
        session,
        carrier,
        next_publish,
        said,
        opener,
        opening,
        ..
    } = net;
    let opening = *opening;
    held::remember(session);
    let publishing = session.is_authority() && now >= *next_publish;
    if publishing {
        *next_publish = now + PUBLISH_MSEC;
    }
    let ready = if publishing {
        carrier.peers()
    } else {
        Vec::new()
    };
    let worked = with_world(|world| {
        for event in events {
            // A handler may have closed the network: nothing more is taken.
            if !held::wanted(opening) {
                return;
            }
            if let Some(peer) = hear(session, carrier, world, event, now)
                && let Some(node) = *opener
            {
                said.push(Said::Joined(node, peer));
            }
        }
        forget_gone(session, world);
        session.poll(world, now);
        publish(session, world, &ready);
    });
    if let Err(error) = worked {
        report(&["GAS_Core: ", error.reason()]);
        return;
    }
    if !held::wanted(opening) {
        return;
    }
    carrier.hello();
    session.flush(carrier);
}

/// Take one event of the wire. Answers the peer whose handshake it closed.
fn hear(
    session: &mut Session,
    carrier: &mut Carrier,
    world: &mut World,
    event: Event,
    now: u64,
) -> Option<PeerId> {
    let mut joined = None;
    match event {
        Event::Joined => carrier.hello(),
        Event::Departed(peer) => {
            if let Some(envelope) = carrier.envelope.as_mut() {
                envelope.forget(peer);
            }
            session.forget_peer(world, peer);
        }
        Event::Packet(from, bytes) => {
            let local = carrier.local();
            if local != 1 && from != 1 {
                return None;
            }
            let Some(mut envelope) = carrier.envelope.take() else {
                let said = session.receive(world, from, &bytes);
                carrier.record_received(from, bytes.len(), said.err());
                return None;
            };
            let mut fresh = carrier.fresh();
            let reading = envelope.read(from, local == 1, &bytes, now, &mut || fresh.take());
            carrier.envelope = Some(envelope);
            if !reading.established && reading.payload.is_none() {
                carrier.record_received(from, bytes.len(), None);
            }
            if let Some(reply) = &reading.reply {
                carrier.reply(reply, from);
            }
            if reading.established {
                joined = Some(from);
                if local != 1 {
                    session.reconnected();
                }
            }
            if let Some(range) = reading.payload {
                let said = session.receive(world, from, &bytes[range.clone()]);
                carrier.record_received(from, range.len(), said.err());
            }
        }
    }
    joined
}

/// An entity that went with its node is no longer a net entity.
fn forget_gone(session: &mut Session, world: &mut World) {
    loop {
        let gone = {
            let registry = session.registry();
            let mut ids = registry.ids();
            ids.find(|id| {
                registry
                    .entity(*id)
                    .is_none_or(|entity| !world.contains(entity))
            })
        };
        let Some(id) = gone else {
            return;
        };
        session.detach(world, id);
    }
}

/// Tell each ready peer what changed in each entity since it last
/// acknowledged: the whole state the first time. An entity that has not
/// changed answers `NothingToUpdate`, which is no news; any other refusal
/// reaches the game as a notice.
fn publish(session: &mut Session, world: &World, peers: &[PeerId]) {
    if peers.is_empty() {
        return;
    }
    let ids: Vec<NetEntityId> = session.registry().ids().collect();
    for id in ids {
        for peer in peers {
            let _ = session.delta_for(world, id, *peer);
        }
    }
}
