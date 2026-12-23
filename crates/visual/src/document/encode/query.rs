//! The record of a query: what it is about, its generator and one line per test.

use super::Writer;
use crate::semantic::{Query, QueryPick};

impl Writer {
    pub(super) fn query(&mut self, held: &Query) {
        let space = if held.volume { " volume" } else { " plane" };
        self.word(space).word(" mask=").number(held.mask);
        self.word(" about ").text(&held.targets).line();
        self.word("points ").word(held.generator.word());
        for (_, number) in held.generator.numbers() {
            self.word(" ").word(&number);
        }
        self.line();
        for test in &held.tests {
            self.word("test ").word(test.what.word());
            let from = if test.from_target {
                " target "
            } else {
                " asker "
            };
            self.word(from).number(test.low.get());
            self.word(" ").number(test.high.get());
            self.word(" ").number(test.weight.get());
            self.word(" ").word(test.curve.word()).line();
        }
        self.word("keep ").word(held.pick.word());
        match held.pick {
            QueryPick::Best => {}
            QueryPick::Top(count) => {
                self.word(" ").number(count);
            }
            QueryPick::Random(percent) => {
                self.word(" ").number(percent);
            }
        }
        self.line();
        if held.renumbered() {
            self.word("ids ").number(held.issued);
            for identity in held.identities() {
                self.word(" ").number(identity);
            }
            self.line();
        }
        self.word("end query").line();
    }
}
