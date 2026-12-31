//! How an answer of the API states the table and the row, or the state tree
//! and the state, a refusal of game content is about.

use super::super::contract::{number, text};
use super::Documents;
use crate::named::{self, Named, Part};
use builder::Json;
use compiler::{Origin, Reason};
use visual::document::DocumentId;

impl Named {
    /// What the refusal says, followed by the names.
    pub(super) fn message(&self, refusal: &compiler::Refusal) -> String {
        let said = refusal.to_string();
        if matches!(refusal.reason, Reason::Finding(_)) {
            return [said.as_str(), &self.in_brackets()].concat();
        }
        let (owner, part) = self.words();
        let owned = [" of ", owner, " ", &self.owner].concat();
        [said.as_str(), &owned, ", ", part, " ", &self.name].concat()
    }

    /// `said` with what was named as a member of its own.
    pub(super) fn told(&self, said: Json) -> Json {
        let Json::Object(mut members) = said else {
            return said;
        };
        let (member, owner) = match self.part {
            Part::Row => ("row", "table"),
            Part::Field => ("field", "table"),
            Part::State => ("state", "tree"),
        };
        let mut named = vec![
            (owner, text(&self.owner)),
            ("name", text(&self.name)),
            ("number", number(u64::from(self.number))),
        ];
        named.extend(self.lacking.iter().map(|held| ("field", text(held))));
        let named = named
            .into_iter()
            .map(|(key, held)| (String::from(key), held));
        members.push((String::from(member), Json::Object(named.collect())));
        Json::Object(members)
    }
}

/// What `refusal` says, with the names of what it is about when they are at hand.
pub(super) fn message(refusal: &compiler::Refusal, documents: &Documents<'_>) -> String {
    named(refusal, documents).map_or_else(|| refusal.to_string(), |held| held.message(refusal))
}

/// The row or the state `refusal` is about, when its document is at hand. The
/// answers of the API have no member for a field of a structure.
pub(super) fn named(refusal: &compiler::Refusal, documents: &Documents<'_>) -> Option<Named> {
    let Some(Origin::Declaration { document, symbol }) = refusal.origin else {
        return None;
    };
    let symbols = documents(DocumentId::new(document))?.symbols();
    let held = named::about(symbols, symbol, &refusal.reason)?;
    (held.part != Part::Field).then_some(held)
}
