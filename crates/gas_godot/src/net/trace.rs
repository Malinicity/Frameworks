//! The last packets that crossed the network and what became of each.

use gas_core::net::{NetRefusal, PeerId};
use std::collections::VecDeque;

pub const LIMIT: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Sent,
    Received,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub way: Way,
    pub peer: PeerId,
    pub bytes: usize,
    /// Sent: the carrier took it. Received: the session accepted it.
    pub accepted: bool,
    pub refusal: Option<NetRefusal>,
    /// Counts every span ever recorded.
    pub ordinal: u64,
}

#[derive(Default)]
pub struct Trace {
    spans: VecDeque<Span>,
    recorded: u64,
}

impl Trace {
    pub fn record(
        &mut self,
        way: Way,
        peer: PeerId,
        bytes: usize,
        refusal: Option<NetRefusal>,
        accepted: bool,
    ) {
        if self.spans.len() >= LIMIT {
            self.spans.pop_front();
        }
        self.spans.push_back(Span {
            way,
            peer,
            bytes,
            accepted,
            refusal,
            ordinal: self.recorded,
        });
        self.recorded += 1;
    }

    /// Newest first.
    pub fn recent(&self) -> Vec<Span> {
        self.spans.iter().rev().copied().collect()
    }
}
