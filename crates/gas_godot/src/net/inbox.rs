//! What the engine's signals delivered and the next pump has not taken yet.
//!
//! The limits are what the protocol can send: no frame is longer than
//! [`MAX_FRAME_BYTES`], and the envelope admits from one peer
//! [`MAX_DATA_PACKETS`] and [`MAX_DATA_BYTES`] in a second, so holding more of
//! one peer only holds what would be refused. The whole inbox holds what
//! sixteen peers may at once: a game that stops pumping stops growing.

use gas_core::net::{MAX_DATA_BYTES, MAX_DATA_PACKETS, MAX_FRAME_BYTES, PeerId};

pub(super) const PEER_PACKETS: usize = MAX_DATA_PACKETS as usize;
pub(super) const PEER_BYTES: usize = MAX_DATA_BYTES;
const BUSY_PEERS: usize = 16;
pub(super) const TOTAL_PACKETS: usize = PEER_PACKETS * BUSY_PEERS;
pub(super) const TOTAL_BYTES: usize = PEER_BYTES * BUSY_PEERS;

pub(super) enum Event {
    Packet(PeerId, Vec<u8>),
    Joined,
    Departed(PeerId),
}

/// What one peer has in the inbox.
struct Sender {
    peer: PeerId,
    packets: usize,
    bytes: usize,
    /// The size of its first packet a limit refused.
    refused: Option<usize>,
}

#[derive(Default)]
pub(super) struct Inbox {
    events: Vec<Event>,
    senders: Vec<Sender>,
    packets: usize,
    bytes: usize,
}

impl Inbox {
    /// Copy a packet in, unless it is over a limit.
    pub fn packet(&mut self, from: PeerId, bytes: &[u8]) {
        if !self.senders.iter().any(|held| held.peer == from) {
            self.senders.push(Sender {
                peer: from,
                packets: 0,
                bytes: 0,
                refused: None,
            });
        }
        let Some(sender) = self.senders.iter_mut().find(|held| held.peer == from) else {
            return;
        };
        let size = bytes.len();
        if size > MAX_FRAME_BYTES
            || sender.packets >= PEER_PACKETS
            || sender.bytes + size > PEER_BYTES
            || self.packets >= TOTAL_PACKETS
            || self.bytes + size > TOTAL_BYTES
        {
            sender.refused.get_or_insert(size);
            return;
        }
        sender.packets += 1;
        sender.bytes += size;
        self.packets += 1;
        self.bytes += size;
        self.events.push(Event::Packet(from, bytes.to_vec()));
    }

    /// Comings and goings are never refused: a lost one leaves a stale peer.
    pub fn note(&mut self, event: Event) {
        self.events.push(event);
    }

    /// Everything held, and the size of the first packet refused of each peer
    /// that had one.
    pub fn take(&mut self) -> (Vec<Event>, Vec<(PeerId, usize)>) {
        let refused = self.senders.iter();
        let refused = refused
            .filter_map(|held| Some((held.peer, held.refused?)))
            .collect();
        self.senders.clear();
        self.packets = 0;
        self.bytes = 0;
        (std::mem::take(&mut self.events), refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packets(events: &[Event]) -> usize {
        let held = events.iter();
        held.filter(|event| matches!(event, Event::Packet(..)))
            .count()
    }

    #[test]
    fn a_frame_longer_than_the_protocol_sends_is_not_held() {
        let mut inbox = Inbox::default();
        inbox.packet(1, &vec![0; MAX_FRAME_BYTES]);
        inbox.packet(1, &vec![0; MAX_FRAME_BYTES + 1]);
        let (events, refused) = inbox.take();
        assert_eq!(packets(&events), 1);
        assert_eq!(refused, [(1, MAX_FRAME_BYTES + 1)]);
    }

    #[test]
    fn a_peer_is_held_no_more_than_the_envelope_admits() {
        let mut inbox = Inbox::default();
        for _ in 0..PEER_PACKETS + 10 {
            inbox.packet(2, &[0]);
        }
        inbox.packet(3, &[0]);
        let (events, refused) = inbox.take();
        assert_eq!(packets(&events), PEER_PACKETS + 1);
        assert_eq!(refused, [(2, 1)]);
        for _ in 0..PEER_BYTES / MAX_FRAME_BYTES + 1 {
            inbox.packet(2, &vec![0; MAX_FRAME_BYTES]);
        }
        let (events, refused) = inbox.take();
        assert_eq!(packets(&events), PEER_BYTES / MAX_FRAME_BYTES);
        assert_eq!(refused, [(2, MAX_FRAME_BYTES)]);
    }

    #[test]
    fn many_peers_together_are_bounded_and_their_comings_are_kept() {
        let mut inbox = Inbox::default();
        let peers = TOTAL_PACKETS / PEER_PACKETS;
        for peer in 0..peers {
            for _ in 0..PEER_PACKETS {
                inbox.packet(peer as PeerId + 1, &[0]);
            }
        }
        inbox.packet(100, &[0]);
        inbox.note(Event::Departed(100));
        let (events, refused) = inbox.take();
        assert_eq!(packets(&events), TOTAL_PACKETS);
        assert_eq!(events.len(), TOTAL_PACKETS + 1);
        assert_eq!(refused, [(100, 1)]);
        inbox.packet(100, &[0]);
        assert_eq!(inbox.take().0.len(), 1, "taking makes room again");
        let frame = vec![0; MAX_FRAME_BYTES];
        for peer in 0..BUSY_PEERS + 4 {
            for _ in 0..PEER_BYTES / MAX_FRAME_BYTES {
                inbox.packet(peer as PeerId + 1, &frame);
            }
        }
        assert_eq!(packets(&inbox.take().0), TOTAL_BYTES / MAX_FRAME_BYTES);
    }
}
