//! The handshake that lets a peer prove it is the one the transport says it
//! is, and the frame that carries every packet after it. The caller brings the
//! clock and the random nonces; nothing here touches the engine.

use super::{MAX_BYTES, PeerId};
use std::collections::BTreeMap;
use std::ops::Range;

pub const NONCE_BYTES: usize = 16;
const TOKEN_BYTES: usize = NONCE_BYTES * 2;
const HEADER_BYTES: usize = 3;
const PREFIX: u8 = 231;
const VERSION: u8 = 2;
pub const MAX_PEERS: usize = 256;
pub const RETRY_MSEC: u64 = 500;
const CHALLENGE_MSEC: u64 = 5_000;
const DATA_WINDOW_MSEC: u64 = 1_000;
/// The most data taken from one peer in a window of a second.
pub const MAX_DATA_PACKETS: u32 = 512;
pub const MAX_DATA_BYTES: usize = 4_194_304;
/// The largest frame either end sends.
pub const MAX_FRAME_BYTES: usize = HEADER_BYTES + TOKEN_BYTES + MAX_BYTES;

pub type Nonce = [u8; NONCE_BYTES];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Hello,
    Challenge,
    Proof,
    Ready,
    Data,
}

impl Kind {
    fn from_byte(byte: u8) -> Option<Self> {
        Some(match byte {
            0 => Self::Hello,
            1 => Self::Challenge,
            2 => Self::Proof,
            3 => Self::Ready,
            4 => Self::Data,
            _ => return None,
        })
    }
}

/// What reading one packet gave.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reading {
    /// A frame to send back to the same peer.
    pub reply: Option<Vec<u8>>,
    /// Where the game's bytes are in the packet that was read.
    pub payload: Option<Range<usize>>,
    /// The peer became ready with this packet.
    pub established: bool,
}

#[derive(Debug)]
struct Link {
    client: Nonce,
    authority: Option<Nonce>,
    ready: bool,
    retry_at: u64,
    challenge_until: u64,
    data_until: u64,
    data_packets: u32,
    data_bytes: usize,
}

impl Link {
    fn token(&self) -> Option<[u8; TOKEN_BYTES]> {
        let authority = self.authority?;
        let mut token = [0; TOKEN_BYTES];
        token[..NONCE_BYTES].copy_from_slice(&self.client);
        token[NONCE_BYTES..].copy_from_slice(&authority);
        Some(token)
    }

    /// A peer may not flood the game with data.
    fn admit(&mut self, clock: u64, count: usize) -> bool {
        if clock >= self.data_until {
            self.data_until = clock + DATA_WINDOW_MSEC;
            self.data_packets = 0;
            self.data_bytes = 0;
        }
        if self.data_packets >= MAX_DATA_PACKETS || self.data_bytes + count > MAX_DATA_BYTES {
            return false;
        }
        self.data_packets += 1;
        self.data_bytes += count;
        true
    }
}

fn frame(kind: Kind, body: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(HEADER_BYTES + body.len());
    packet.extend_from_slice(&[PREFIX, VERSION, kind as u8]);
    packet.extend_from_slice(body);
    packet
}

/// Whether two tokens are equal, in the same time whatever they hold.
fn same(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len() && left.iter().zip(right).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

#[derive(Debug, Default)]
pub struct Envelope {
    links: BTreeMap<PeerId, Link>,
}

impl Envelope {
    pub fn reset(&mut self) {
        self.links.clear();
    }

    pub fn forget(&mut self, peer: PeerId) {
        self.links.remove(&peer);
    }

    pub fn ready(&self, peer: PeerId) -> bool {
        self.links.get(&peer).is_some_and(|link| link.ready)
    }

    pub fn established_peers(&self) -> Vec<PeerId> {
        let ready = self.links.iter().filter(|(_, link)| link.ready);
        ready.map(|(peer, _)| *peer).collect()
    }

    /// The client's first frame, repeated every [`RETRY_MSEC`] until the
    /// peer is ready. None while it is too soon or the peer is ready.
    pub fn client_hello(
        &mut self,
        peer: PeerId,
        now: u64,
        fresh: &mut dyn FnMut() -> Option<Nonce>,
    ) -> Option<Vec<u8>> {
        if !self.links.contains_key(&peer) {
            if self.links.len() >= MAX_PEERS {
                return None;
            }
            let client = fresh()?;
            self.links.insert(peer, Link::new(client, None));
        }
        let link = self.links.get_mut(&peer)?;
        if link.ready || now < link.retry_at {
            return None;
        }
        link.retry_at = now + RETRY_MSEC;
        Some(frame(Kind::Hello, &link.client))
    }

    /// Frame `payload` for a ready peer, into `out`. Whether it was framed.
    pub fn wrap(&self, peer: PeerId, payload: &[u8], out: &mut Vec<u8>) -> bool {
        let token = self
            .links
            .get(&peer)
            .filter(|link| link.ready)
            .and_then(Link::token);
        let Some(token) = token else {
            return false;
        };
        if payload.is_empty() || payload.len() > MAX_BYTES {
            return false;
        }
        out.clear();
        out.extend_from_slice(&[PREFIX, VERSION, Kind::Data as u8]);
        out.extend_from_slice(&token);
        out.extend_from_slice(payload);
        true
    }

    pub fn read(
        &mut self,
        peer: PeerId,
        authority: bool,
        packet: &[u8],
        now: u64,
        fresh: &mut dyn FnMut() -> Option<Nonce>,
    ) -> Reading {
        let mut reading = Reading::default();
        if peer <= 0
            || packet.len() < HEADER_BYTES
            || packet.len() > MAX_FRAME_BYTES
            || packet[0] != PREFIX
            || packet[1] != VERSION
        {
            return reading;
        }
        let (Some(kind), body) = (Kind::from_byte(packet[2]), &packet[HEADER_BYTES..]) else {
            return reading;
        };
        if kind == Kind::Hello && authority {
            reading.reply = self.challenge(peer, body, now, fresh);
            return reading;
        }
        let Some(link) = self.links.get_mut(&peer) else {
            return reading;
        };
        if authority && !link.ready && now >= link.challenge_until {
            self.links.remove(&peer);
            return reading;
        }
        if kind == Kind::Challenge && !authority {
            if !link.ready && body.len() == TOKEN_BYTES && body[..NONCE_BYTES] == link.client {
                let mut theirs = [0; NONCE_BYTES];
                theirs.copy_from_slice(&body[NONCE_BYTES..]);
                link.authority = Some(theirs);
                reading.reply = link.token().map(|token| frame(Kind::Proof, &token));
            }
            return reading;
        }
        let Some(token) = link.token() else {
            return reading;
        };
        if body.len() < TOKEN_BYTES || !same(&body[..TOKEN_BYTES], &token) {
            return reading;
        }
        let exact = body.len() == TOKEN_BYTES;
        match kind {
            Kind::Proof if authority && exact => {
                reading.established = !link.ready;
                link.ready = true;
                reading.reply = Some(frame(Kind::Ready, &token));
            }
            Kind::Ready if !authority && exact => {
                reading.established = !link.ready;
                link.ready = true;
            }
            Kind::Data if link.ready && !exact && link.admit(now, packet.len()) => {
                reading.payload = Some(HEADER_BYTES + TOKEN_BYTES..packet.len());
            }
            _ => {}
        }
        reading
    }

    fn challenge(
        &mut self,
        peer: PeerId,
        body: &[u8],
        now: u64,
        fresh: &mut dyn FnMut() -> Option<Nonce>,
    ) -> Option<Vec<u8>> {
        let client: Nonce = body.try_into().ok()?;
        let stale = self
            .links
            .get(&peer)
            .is_some_and(|link| !link.ready && now >= link.challenge_until);
        if stale {
            self.links.remove(&peer);
        }
        if let Some(link) = self.links.get(&peer) {
            let token = link.token()?;
            return (link.client == client).then(|| frame(Kind::Challenge, &token));
        }
        if self.links.len() >= MAX_PEERS {
            self.links
                .retain(|_, link| link.ready || now < link.challenge_until);
        }
        if self.links.len() >= MAX_PEERS {
            return None;
        }
        let authority = fresh()?;
        let link = Link::new(client, Some(authority));
        let held = self.links.entry(peer).or_insert(link);
        held.challenge_until = now + CHALLENGE_MSEC;
        let token = held.token()?;
        Some(frame(Kind::Challenge, &token))
    }
}

impl Link {
    fn new(client: Nonce, authority: Option<Nonce>) -> Self {
        Self {
            client,
            authority,
            ready: false,
            retry_at: 0,
            challenge_until: 0,
            data_until: 0,
            data_packets: 0,
            data_bytes: 0,
        }
    }
}
