//! The table and the row a refusal of game content is about, by their names.

use super::super::contract::{number, object, text};
use super::Documents;
use builder::Json;
use compiler::{Origin, Reason};
use visual::document::DocumentId;
use visual::semantic::Held;

pub(super) struct Refused {
    table: String,
    name: String,
    number: u32,
}

impl Refused {
    /// What the refusal says, followed by the names of the row.
    pub(super) fn message(&self, refusal: &compiler::Refusal) -> String {
        [
            &refusal.to_string(),
            " of table ",
            &self.table,
            ", row ",
            &self.name,
        ]
        .concat()
    }

    /// `said` with the row as a member of its own.
    pub(super) fn told(&self, said: Json) -> Json {
        let Json::Object(mut members) = said else {
            return said;
        };
        let row = object([
            ("table", text(&self.table)),
            ("name", text(&self.name)),
            ("number", number(u64::from(self.number))),
        ]);
        members.push((String::from("row"), row));
        Json::Object(members)
    }
}

/// The row `refusal` is about, when it is about a row of a table that is at hand.
pub(super) fn row(refusal: &compiler::Refusal, documents: &Documents<'_>) -> Option<Refused> {
    let Reason::TableContent {
        field: false, at, ..
    } = refusal.reason
    else {
        return None;
    };
    let Some(Origin::Declaration { document, symbol }) = refusal.origin else {
        return None;
    };
    let held = documents(DocumentId::new(document))?;
    let content = held
        .symbols()
        .contents
        .iter()
        .find(|held| held.id == symbol)?;
    let Held::Table(table) = &content.what else {
        return None;
    };
    let index = usize::try_from(at.checked_sub(1)?).ok()?;
    Some(Refused {
        table: content.name.to_string(),
        name: table.rows.get(index)?.name.to_string(),
        number: at,
    })
}
