//! The fields of one answer of an offer.

use super::super::markup::unkeyed;
use super::check::{Slot, change_at};
use super::{ANSWER_CHECKS, Answer, Field, Part, Then, field, renamed, reworded};
use crate::semantic::content::dialogue::Offer;

impl Offer {
    pub(super) fn fields(&self, at: u8) -> Vec<Field> {
        let mut fields = vec![
            field(
                Part::Answer(at, Answer::Text),
                "Text",
                unkeyed(&self.text).0,
            ),
            field(
                Part::Answer(at, Answer::LineKey),
                "Key",
                unkeyed(&self.text).1,
            ),
            field(
                Part::Answer(at, Answer::Disabled),
                "Text while it cannot be taken",
                said(&self.disabled),
            ),
        ];
        for (row, check) in (0..).zip(&self.shown) {
            let label = if row == 0 { "Shown if" } else { "And shown if" };
            let answers = [Answer::Shown, Answer::ShownKey, Answer::ShownValue];
            let parts = answers.map(|answer| Part::Answer(at, answer(row)));
            fields.extend(check.fields(label, parts, &ANSWER_CHECKS));
        }
        for (row, check) in (0..).zip(&self.usable) {
            let label = if row == 0 {
                "Usable if"
            } else {
                "And usable if"
            };
            let answers = [Answer::Usable, Answer::UsableKey, Answer::UsableValue];
            let parts = answers.map(|answer| Part::Answer(at, answer(row)));
            fields.extend(check.fields(label, parts, &ANSWER_CHECKS));
        }
        fields.push(field(
            Part::Answer(at, Answer::Then),
            "Then",
            self.then.said(),
        ));
        fields
    }

    pub(super) fn set(&mut self, part: Answer, text: &str) -> Result<(), &'static str> {
        match part {
            Answer::Text => self.text = reworded(&self.text, text),
            Answer::LineKey => self.text = renamed(&self.text, text)?,
            Answer::Disabled => {
                self.disabled = Some(text).filter(|text| !text.is_empty()).map(Into::into);
            }
            Answer::Shown(row) => change_at(&mut self.shown, row, Slot::Word, text)?,
            Answer::ShownKey(row) => change_at(&mut self.shown, row, Slot::Key, text)?,
            Answer::ShownValue(row) => change_at(&mut self.shown, row, Slot::Value, text)?,
            Answer::Usable(row) => change_at(&mut self.usable, row, Slot::Word, text)?,
            Answer::UsableKey(row) => change_at(&mut self.usable, row, Slot::Key, text)?,
            Answer::UsableValue(row) => change_at(&mut self.usable, row, Slot::Value, text)?,
            Answer::Then => self.then = Then::typed(text)?,
        }
        Ok(())
    }
}

fn said(text: &Option<Box<str>>) -> &str {
    match text {
        Some(text) => text,
        None => "",
    }
}
