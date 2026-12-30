//! The record of a query: what it is about, its generator and one line per test.

use super::Writer;
use crate::semantic::{Query, QueryField, TestPart};

impl Writer {
    pub(super) fn query(&mut self, held: &Query) {
        let space = if held.volume { " volume" } else { " plane" };
        self.word(space).word(" mask=").number(held.mask);
        self.word(" about ").text(&held.targets).line();
        self.word("points ").word(held.generator.word());
        for (at, (_, number)) in held.generator.numbers().enumerate() {
            self.word(" ")
                .word(&held.said(QueryField::Number(at), number));
        }
        self.line();
        for (at, test) in held.tests.iter().enumerate() {
            self.word("test ").word(test.what.word());
            let from = if test.from_target {
                " target "
            } else {
                " asker "
            };
            self.word(from);
            let numbers = [
                (TestPart::Low, test.low),
                (TestPart::High, test.high),
                (TestPart::Weight, test.weight),
            ];
            for (part, number) in numbers {
                match held.cell(QueryField::Test(at, part)) {
                    Some(cell) => self.word(&cell.shown()),
                    None => self.number(number.get()),
                };
                self.word(" ");
            }
            self.word(test.curve.word()).line();
        }
        self.word("keep ").word(held.pick.word());
        if let Some(amount) = held.pick.amount() {
            self.word(" ")
                .word(&held.said(QueryField::Amount, amount.to_string()));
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
