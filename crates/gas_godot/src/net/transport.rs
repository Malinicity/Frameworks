//! A `SceneMultiplayer` as the carrier of the core's packets. What arrives is
//! held until the next pump, so no game code runs inside an engine signal. The
//! pump is the tree's `process_frame`, paused or not, with or without components.

use super::inbox::{Event, Inbox};
use super::trace::{Trace, Way};
use crate::report::{refused, report};
use gas_core::net::{Envelope, NetRefusal, Nonce, PeerId, Transport};
use godot::classes::ENetMultiplayerPeer;
use godot::classes::multiplayer_peer::{ConnectionStatus, TransferMode};
use godot::classes::{
    Crypto, Engine, MultiplayerPeer, OfflineMultiplayerPeer, SceneMultiplayer, SceneTree, Time,
};
use godot::global::Error;
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const SIGNALS: [&str; 3] = ["peer_packet", "peer_connected", "peer_disconnected"];

const FRAME: &str = "process_frame";

thread_local! {
    /// The peer this adapter last laid on a tree: its own to replace.
    static LAID: Cell<Option<InstanceId>> = const { Cell::new(None) };
}

/// The game's `SceneMultiplayer` of the tree of `node`, to lay a peer on. None,
/// saying why, when the game already has a network there: it stays.
pub(super) fn free_api(node: &Gd<Node>) -> Option<Gd<SceneMultiplayer>> {
    let api = node.get_tree().get_multiplayer();
    let Ok(api) = api.try_cast::<SceneMultiplayer>() else {
        refused(&["GAS_Core: the tree's multiplayer is not a SceneMultiplayer; it stays."]);
        return None;
    };
    if api.get_multiplayer_peer().is_some_and(serves_the_game) {
        refused(&["GAS_Core: the game already has a network of its own; it stays."]);
        return None;
    }
    Some(api)
}

fn serves_the_game(peer: Gd<MultiplayerPeer>) -> bool {
    Some(peer.instance_id()) != LAID.get()
        && peer.get_connection_status() != ConnectionStatus::DISCONNECTED
        && peer.try_cast::<OfflineMultiplayerPeer>().is_err()
}

pub(super) fn lay(api: &mut Gd<SceneMultiplayer>, peer: &Gd<ENetMultiplayerPeer>) {
    api.set_multiplayer_peer(peer);
    LAID.set(Some(peer.instance_id()));
}

/// Pump on every frame of the tree. None, saying why, with no tree to ask.
fn drive() -> Option<Callable> {
    let main = Engine::singleton().get_main_loop();
    let Some(mut tree) = main.and_then(|main| main.try_cast::<SceneTree>().ok()) else {
        report(&["GAS_Core: with no SceneTree the network does not advance."]);
        return None;
    };
    let hook = Callable::from_fn(FRAME, |_| super::pump());
    tree.connect(FRAME, &hook);
    Some(hook)
}

pub(super) struct Carrier {
    api: Gd<SceneMultiplayer>,
    /// Present when peers must prove themselves before data is taken.
    pub envelope: Option<Envelope>,
    inbox: Rc<RefCell<Inbox>>,
    hooks: Vec<Callable>,
    frame: Option<Callable>,
    crypto: Gd<Crypto>,
    framed: Vec<u8>,
    pub trace: Trace,
}

impl Carrier {
    pub fn bind(mut api: Gd<SceneMultiplayer>, sessions: bool) -> Self {
        api.set_allow_object_decoding(false);
        let inbox: Rc<RefCell<Inbox>> = Rc::default();
        let (packets, joins, leaves) = (Rc::clone(&inbox), Rc::clone(&inbox), Rc::clone(&inbox));
        let hooks = vec![
            Callable::from_fn("peer_packet", move |said| {
                let from = said.first().and_then(|held| held.try_to::<i64>().ok());
                let bytes = said
                    .get(1)
                    .and_then(|held| held.try_to::<PackedByteArray>().ok());
                if let (Some(from), Some(bytes)) = (from, bytes) {
                    packets.borrow_mut().packet(from, bytes.as_slice());
                }
            }),
            Callable::from_fn("peer_connected", move |_| {
                joins.borrow_mut().note(Event::Joined);
            }),
            Callable::from_fn("peer_disconnected", move |said| {
                if let Some(peer) = said.first().and_then(|held| held.try_to::<i64>().ok()) {
                    leaves.borrow_mut().note(Event::Departed(peer));
                }
            }),
        ];
        for (name, hook) in SIGNALS.iter().zip(&hooks) {
            api.connect(*name, hook);
        }
        Self {
            api,
            envelope: sessions.then(Envelope::default),
            inbox,
            hooks,
            frame: drive(),
            crypto: Crypto::new_gd(),
            framed: Vec::new(),
            trace: Trace::default(),
        }
    }

    pub fn unbind(&mut self) {
        let main = Engine::singleton().get_main_loop();
        let tree = main.and_then(|main| main.try_cast::<SceneTree>().ok());
        if let (Some(mut tree), Some(hook)) = (tree, self.frame.take())
            && tree.is_connected(FRAME, &hook)
        {
            tree.disconnect(FRAME, &hook);
        }
        if !self.api.is_instance_valid() {
            return;
        }
        for (name, hook) in SIGNALS.iter().zip(&self.hooks) {
            if self.api.is_connected(*name, hook) {
                self.api.disconnect(*name, hook);
            }
        }
    }

    /// What arrived since the last call. What a limit refused is traced, one
    /// span for each peer.
    pub fn take_events(&mut self) -> Vec<Event> {
        let (events, refused) = self.inbox.borrow_mut().take();
        for (peer, bytes) in refused {
            self.record_received(peer, bytes, Some(NetRefusal::Policy));
        }
        events
    }

    pub fn now(&self) -> u64 {
        Time::singleton().get_ticks_msec()
    }

    /// A random nonce, or none when the engine could not make one.
    pub fn fresh(&mut self) -> Option<Nonce> {
        self.crypto
            .generate_random_bytes(16)
            .as_slice()
            .try_into()
            .ok()
    }

    fn connected(&self) -> bool {
        self.api
            .get_multiplayer_peer()
            .is_some_and(|peer| peer.get_connection_status() == ConnectionStatus::CONNECTED)
    }

    /// Answer a handshake frame, and keep a trace of it.
    pub fn reply(&mut self, frame: &[u8], to: PeerId) {
        let sent = self.send_raw(frame, to);
        self.trace.record(Way::Sent, to, frame.len(), None, sent);
    }

    pub fn record_received(&mut self, from: PeerId, bytes: usize, refusal: Option<NetRefusal>) {
        self.trace
            .record(Way::Received, from, bytes, refusal, refusal.is_none());
    }

    pub fn local(&self) -> PeerId {
        if self.connected() {
            i64::from(self.api.get_unique_id())
        } else {
            0
        }
    }

    /// Send a frame as it is, reliably.
    pub fn send_raw(&mut self, bytes: &[u8], to: PeerId) -> bool {
        let (Ok(to), true) = (i32::try_from(to), self.connected()) else {
            return false;
        };
        let packet = PackedByteArray::from(bytes);
        let sent = self
            .api
            .send_bytes_ex(&packet)
            .id(to)
            .mode(TransferMode::RELIABLE)
            .done();
        sent == Error::OK
    }

    /// The first frame of a client toward the authority, when it is due.
    pub fn hello(&mut self) {
        if self.local() == 1 || !self.peer_ids().contains(&1) {
            return;
        }
        let now = self.now();
        let mut fresh = self.fresh();
        let frame = self
            .envelope
            .as_mut()
            .and_then(|envelope| envelope.client_hello(1, now, &mut || fresh.take()));
        if let Some(frame) = frame {
            let sent = self.send_raw(&frame, 1);
            self.trace.record(Way::Sent, 1, frame.len(), None, sent);
        }
    }

    fn peer_ids(&self) -> Vec<PeerId> {
        if !self.connected() {
            return Vec::new();
        }
        self.api
            .get_peers()
            .as_slice()
            .iter()
            .map(|peer| i64::from(*peer))
            .collect()
    }
}

impl Transport for Carrier {
    fn peers(&self) -> Vec<PeerId> {
        let all = self.peer_ids();
        match &self.envelope {
            Some(envelope) => all
                .into_iter()
                .filter(|peer| envelope.ready(*peer))
                .collect(),
            None => all,
        }
    }

    fn send(&mut self, packet: &[u8], to: PeerId) -> bool {
        if packet.is_empty() {
            return false;
        }
        let Some(envelope) = &self.envelope else {
            let sent = self.send_raw(packet, to);
            self.trace.record(Way::Sent, to, packet.len(), None, sent);
            return sent;
        };
        let mut framed = std::mem::take(&mut self.framed);
        let sent = envelope.wrap(to, packet, &mut framed) && self.send_raw(&framed, to);
        self.framed = framed;
        self.trace.record(Way::Sent, to, packet.len(), None, sent);
        sent
    }
}
