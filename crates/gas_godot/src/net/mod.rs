//! The network of a game: one core [`Session`] on the one world, carried by a
//! `SceneMultiplayer`. The game opens it; a component binds to a net id; the
//! component's frame pumps it.

mod trace;
mod transport;

pub use trace::{Span, Way};

use crate::report::report;
use crate::{AbilitySystemComponent, with_world};
use gas_core::net::Transport;
use gas_core::net::{NetEntityId, NetNotice, PeerId, Session};
use gas_core::world::World;
use godot::classes::SceneMultiplayer;
use godot::prelude::*;
use std::cell::RefCell;
use transport::{Carrier, Event};

struct Net {
    session: Session,
    carrier: Carrier,
    pumped: u64,
    /// When the authority next tells its peers what changed.
    next_publish: u64,
}

/// How often the authority tells each ready peer what changed, in milliseconds.
const PUBLISH_MSEC: u64 = 50;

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
    with_net(|session, _| session.take_notices())
        .into_iter()
        .flatten()
        .collect()
}

/// Make a component the node of net entity `id`.
pub fn bind(component: &Gd<AbilitySystemComponent>, id: i64, owner: Option<PeerId>) -> bool {
    let (Some(entity), Some(id)) = (component.bind().entity(), NetEntityId::new(id)) else {
        return false;
    };
    with_net(|session, world| session.attach(world, id, entity, owner)).is_some_and(|bound| bound)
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

/// Once a frame: hear what arrived, say what is due, send what is queued.
pub(crate) fn pump(frame: u64) {
    let Some(mut net) = NET.with_borrow_mut(Option::take) else {
        return;
    };
    if net.pumped != frame {
        net.pumped = frame;
        run(&mut net);
    }
    NET.with_borrow_mut(|held| *held = Some(net));
}

fn run(net: &mut Net) {
    let events = net.carrier.take_events();
    let now = net.carrier.now();
    let Net {
        session,
        carrier,
        next_publish,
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
            hear(session, carrier, world, event, now);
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

fn hear(session: &mut Session, carrier: &mut Carrier, world: &mut World, event: Event, now: u64) {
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
                return;
            }
            let Some(mut envelope) = carrier.envelope.take() else {
                let said = session.receive(world, from, &bytes);
                carrier.record_received(from, bytes.len(), said.err());
                return;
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
            if reading.established && local != 1 {
                session.reconnected();
            }
            if let Some(range) = reading.payload {
                let said = session.receive(world, from, &bytes[range.clone()]);
                carrier.record_received(from, range.len(), said.err());
            }
        }
    }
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
