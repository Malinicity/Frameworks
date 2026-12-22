//! The network of a game: one core [`Session`] on the one world, carried by a
//! `SceneMultiplayer`. The game opens it; a component binds to a net id; the
//! component's frame pumps it.

mod said;
mod trace;
mod transport;

pub use trace::{Span, Way};

use crate::report::report;
use crate::{AbilitySystemComponent, library, with_world};
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::net::Transport;
use gas_core::net::{NetEntityId, NetNotice, PeerId, Role, Session, Start};
use gas_core::world::World;
use godot::classes::multiplayer_peer::ConnectionStatus;
use godot::classes::{ENetMultiplayerPeer, SceneMultiplayer};
use godot::global::Error;
use godot::prelude::*;
use said::Said;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use transport::{Carrier, Event};

struct Net {
    session: Session,
    carrier: Carrier,
    pumped: u64,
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

thread_local! {
    /// Taken out while it works: a call from inside a call finds nothing.
    static NET: RefCell<Option<Net>> = const { RefCell::new(None) };
}

/// Carry `session` over `api`. With `sessions`, peers prove themselves before
/// the game hears them. Whether it opened; an open network stays.
pub fn open(session: Session, api: Gd<SceneMultiplayer>, sessions: bool) -> bool {
    NET.with_borrow_mut(|held| {
        if held.is_some() {
            return false;
        }
        let mut carrier = Carrier::bind(api, sessions);
        carrier.hello();
        *held = Some(Net {
            session,
            carrier,
            pumped: 0,
            next_publish: 0,
            heard: VecDeque::new(),
            nodes: BTreeMap::new(),
            said: Vec::new(),
            opener: None,
        });
        true
    })
}

/// Close the session and let go of the carrier.
pub fn close() {
    let Some(mut net) = NET.with_borrow_mut(Option::take) else {
        return;
    };
    net.carrier.unbind();
    if with_world(|world| net.session.close(world)).is_err() {
        report(&["GAS_Core: the network was closed while the world was at work."]);
    }
}

/// Work with the session and the world. None when no network is open or it is
/// at work already.
pub fn with_net<R>(work: impl FnOnce(&mut Session, &mut World) -> R) -> Option<R> {
    let mut net = NET.with_borrow_mut(Option::take)?;
    let done = with_world(|world| work(&mut net.session, world)).ok();
    NET.with_borrow_mut(|held| *held = Some(net));
    done
}

/// The last packets sent and received, newest first. Empty with no network.
pub fn recent_traffic() -> Vec<Span> {
    NET.with_borrow(|held| {
        held.as_ref()
            .map_or_else(Vec::new, |net| net.carrier.trace.recent())
    })
}

/// What the game has to hear of the network since the last call.
pub fn take_notices() -> Vec<NetNotice> {
    NET.with_borrow_mut(|held| {
        held.as_mut().map_or_else(Vec::new, |net| {
            keep(net);
            net.heard.drain(..).collect()
        })
    })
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

/// Carry a session over an ENet `peer` of the tree of `node`.
fn carry(node: &Gd<Node>, peer: &Gd<ENetMultiplayerPeer>, role: Role, me: PeerId) -> bool {
    let Some(catalog) = library().map(|held| held.catalog().clone()) else {
        report(&["GAS_Core: no world is installed to carry over a network."]);
        return false;
    };
    let mut api = SceneMultiplayer::new_gd();
    api.set_multiplayer_peer(peer);
    node.get_tree().set_multiplayer(&api);
    if !open(Session::new(role, me, catalog), api, true) {
        return false;
    }
    let opener = node.instance_id();
    NET.with_borrow_mut(|held| {
        if let Some(net) = held {
            net.opener = Some(opener);
        }
    });
    true
}

/// Whether a network is open, or at work.
fn carrying() -> bool {
    NET.with(|held| held.try_borrow().map_or(true, |held| held.is_some()))
}

/// Serve on `port` and be the authority.
pub fn host(node: &Gd<Node>, port: i64) -> bool {
    let Ok(port) = i32::try_from(port) else {
        return false;
    };
    if carrying() {
        return false;
    }
    let mut peer = ENetMultiplayerPeer::new_gd();
    peer.create_server(port) == Error::OK && carry(node, &peer, Role::Authority, AUTHORITY_PEER)
}

/// Join the authority at `address` and `port` as a replica.
pub fn join(node: &Gd<Node>, address: &str, port: i64) -> bool {
    let Ok(port) = i32::try_from(port) else {
        return false;
    };
    if carrying() {
        return false;
    }
    let mut peer = ENetMultiplayerPeer::new_gd();
    if peer.create_client(address, port) != Error::OK
        || peer.get_connection_status() == ConnectionStatus::DISCONNECTED
    {
        return false;
    }
    let me = i64::from(peer.get_unique_id());
    carry(node, &peer, Role::Client, me)
}

/// What activating `handle` does from this end: run here, asked of the
/// authority, or refused.
pub(crate) fn start(entity: EntityId, handle: AbilityHandle) -> Start {
    if !carrying() {
        return Start::RunNow;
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
    NET.with_borrow_mut(|held| {
        if let Some(net) = held {
            net.nodes.insert(id, node);
        }
    });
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

/// Once a frame: hear what arrived, say what is due, send what is queued.
pub(crate) fn pump(frame: u64) {
    let Some(mut net) = NET.with_borrow_mut(Option::take) else {
        return;
    };
    if net.pumped != frame {
        net.pumped = frame;
        run(&mut net);
    }
    keep(&mut net);
    let said = std::mem::take(&mut net.said);
    NET.with_borrow_mut(|held| *held = Some(net));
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
        ..
    } = net;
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
