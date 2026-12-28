//! The fields of one answer of an offer.

use super::super::markup::unkeyed;
use super::check::{Slot, change};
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
        let parts = [
            (
                &self.shown,
                "Shown if",
                [Answer::Shown, Answer::ShownKey, Answer::ShownValue],
            ),
            (
                &self.usable,
                "Usable if",
                [Answer::Usable, Answer::UsableKey, Answer::UsableValue],
            ),
        ];
        for (check, label, answers) in parts {
            let parts = answers.map(|answer| Part::Answer(at, answer));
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
            Answer::Shown => self.shown = change(&self.shown, Slot::Word, text)?,
            Answer::ShownKey => self.shown = change(&self.shown, Slot::Key, text)?,
            Answer::ShownValue => {
                self.shown = change(&self.shown, Slot::Value, text)?;
            }
            Answer::Usable => self.usable = change(&self.usable, Slot::Word, text)?,
            Answer::UsableKey => {
                self.usable = change(&self.usable, Slot::Key, text)?;
            }
            Answer::UsableValue => {
                self.usable = change(&self.usable, Slot::Value, text)?;
            }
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
