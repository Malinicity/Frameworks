//! The record of a dialogue: one line per beat, one per answer.

use super::Writer;
use crate::semantic::{Act, Beat, Check, Dialogue, Offer, RowRef, Then};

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
                    checks,
                    then,
                    otherwise,
                } => {
                    self.word("branch ").checks(checks);
                    self.then(*then).then(*otherwise).line();
                }
                Beat::Random { ways } => {
                    self.word("random ").number(ways.len()).line();
                    for (weight, then) in ways {
                        self.word("way ").number(weight);
                        self.then(*then).line();
                    }
                }
                Beat::Do { act, then } => {
                    self.word("do ").act(act);
                    self.then(*then).line();
                }
            }
        }
        self.word("end dialogue").line();
    }

    /// A row by its name in quotes, or a number where it has none.
    pub(super) fn row(&mut self, row: &RowRef) -> &mut Self {
        match row {
            RowRef::Named(name) => self.text(name),
            RowRef::Number(number) => self.number(number),
        }
    }

    fn offer(&mut self, offer: &Offer) {
        self.word("option ").text(&offer.text);
        match &offer.disabled {
            Some(text) => self.word(" disabled ").text(text),
            None => self.word(" plain"),
        };
        self.word(" ")
            .checks(&offer.shown)
            .word(" ")
            .checks(&offer.usable);
        self.then(offer.then).line();
    }

    fn then(&mut self, then: Then) -> &mut Self {
        match then {
            Then::Beat(at) => self.word(" ").number(at),
            Then::End => self.word(" end"),
        }
    }

    /// One condition as it has always been written, so that a document that asks one at a
    /// time stays as it was; several as `all`, their number and each of them.
    fn checks(&mut self, checks: &[Check]) -> &mut Self {
        if let [one] = checks {
            return self.check(one);
        }
        self.word("all ").number(checks.len());
        for check in checks {
            self.word(" ").check(check);
        }
        self
    }

    pub(super) fn check(&mut self, check: &Check) -> &mut Self {
        self.word(check.word());
        if *check != Check::Always {
            let (key, value) = check.pair();
            self.word(" ").row(&key).word(" ").number(value);
        }
        self
    }

    pub(super) fn act(&mut self, act: &Act) -> &mut Self {
        self.word(act.word()).word(" ").row(&act.key());
        if let Some(count) = act.count() {
            self.word(" ").number(count);
        }
        if let Some((give, units)) = act.handed() {
            self.word(" ").row(give).word(" ").number(units);
        }
        self
    }
}
