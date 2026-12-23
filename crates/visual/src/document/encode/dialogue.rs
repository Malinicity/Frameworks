//! The record of a dialogue: one line per beat, one per answer.

use super::Writer;
use crate::semantic::{Act, Beat, Check, Dialogue, Offer, Then};

impl Writer {
    pub(super) fn dialogue(&mut self, held: &Dialogue) {
        self.line();
        for beat in &held.beats {
            match beat {
                Beat::Say {
                    speaker,
                    text,
                    then,
                } => {
                    self.word("say ").number(speaker).word(" ").text(text);
                    self.then(*then).line();
                }
                Beat::Offer { options } => {
                    self.word("offer ").number(options.len()).line();
                    options.iter().for_each(|offer| self.offer(offer));
                }
                Beat::Ask { into, then } => {
                    self.word("ask ").number(into);
                    self.then(*then).line();
                }
                Beat::Event { key, then } => {
                    self.word("event ").number(key);
                    self.then(*then).line();
                }
                Beat::Call { dialogue, then } => {
                    self.word("call ");
                    match dialogue {
                        Some(id) => self.number(id.number()),
                        None => self.word("none"),
                    };
                    self.then(*then).line();
                }
                Beat::Wait { millis, then } => {
                    self.word("wait ").number(millis);
                    self.then(*then).line();
                }
                Beat::Branch {
                    check,
                    then,
                    otherwise,
                } => {
                    self.word("branch ").check(*check);
                    self.then(*then).then(*otherwise).line();
                }
                Beat::Do { act, then } => {
                    self.word("do ").act(*act);
                    self.then(*then).line();
                }
            }
        }
        self.word("end dialogue").line();
    }

    fn offer(&mut self, offer: &Offer) {
        self.word("option ").text(&offer.text);
        match &offer.disabled {
            Some(text) => self.word(" disabled ").text(text),
            None => self.word(" plain"),
        };
        self.word(" ")
            .check(offer.shown)
            .word(" ")
            .check(offer.usable);
        self.then(offer.then).line();
    }

    fn then(&mut self, then: Then) -> &mut Self {
        match then {
            Then::Beat(at) => self.word(" ").number(at),
            Then::End => self.word(" end"),
        }
    }

    pub(super) fn check(&mut self, check: Check) -> &mut Self {
        self.word(check.word());
        if check != Check::Always {
            let (key, value) = check.pair();
            self.word(" ").number(key).word(" ").number(value);
        }
        self
    }

    pub(super) fn act(&mut self, act: Act) -> &mut Self {
        self.word(act.word()).word(" ").number(act.key());
        if let Some(count) = act.count() {
            self.word(" ").number(count);
        }
        if let Some((give, units)) = act.handed() {
            self.word(" ").number(give).word(" ").number(units);
        }
        self
    }
}
