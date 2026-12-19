//! What a function says of being asked for by the games of others.

use super::super::names::name;
use super::Writer;
use crate::semantic::{Caller, Remote, Transfer};

pub(in crate::document) const CALLERS: [(Caller, &str); 2] =
    [(Caller::Authority, "authority"), (Caller::Anyone, "anyone")];
pub(in crate::document) const TRANSFERS: [(Transfer, &str); 3] = [
    (Transfer::Reliable, "reliable"),
    (Transfer::Unreliable, "unreliable"),
    (Transfer::Ordered, "ordered"),
];

impl Writer {
    pub(super) fn remote(&mut self, remote: &Remote) {
        let caller = name(&CALLERS, remote.caller).map_or("", |word| word);
        let transfer = name(&TRANSFERS, remote.transfer).map_or("", |word| word);
        self.word(" remote=").word(caller);
        self.word(" ").word(transfer);
        self.word(" channel=").number(remote.channel);
        if remote.local {
            self.word(" local");
        }
        if let Some(check) = remote.check {
            self.word(" check=").number(check.number());
        }
    }
}
