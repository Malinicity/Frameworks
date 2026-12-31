//! Which row, field or state a refusal or a finding about game content is
//! about, by the names the author gave: decided here alone, for the API, the
//! lines of a build and the findings panel.

use compiler::Reason;
use visual::authoring::{Code, Diagnostic};
use visual::graph::SymbolId;
use visual::semantic::{Held, Symbols};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Part {
    Row,
    /// A field of the structure of a table.
    Field,
    State,
}

pub(crate) struct Named {
    pub part: Part,
    /// The table or the state tree.
    pub owner: String,
    pub name: String,
    /// The field that lacks a value, of a row that lacks one.
    pub lacking: Option<String>,
    /// Counted from one.
    pub number: u32,
}

impl Named {
    /// What the owner and the part are, in words.
    pub(crate) const fn words(&self) -> (&'static str, &'static str) {
        match self.part {
            Part::Row => ("table", "row"),
            Part::Field => ("table", "field"),
            Part::State => ("state tree", "state"),
        }
    }

    /// The names, for a message that ends in a sentence of its own.
    pub(crate) fn in_brackets(&self) -> String {
        let (owner, part) = self.words();
        let lacking = self.lacking.as_deref();
        let field = lacking.map_or_else(String::new, |held| [", field ", held].concat());
        let named = [owner, " ", &self.owner, ", ", part, " ", &self.name].concat();
        [" (", &named, &field, ")"].concat()
    }
}

/// The first row of the table `id` that lacks a value.
fn gap(symbols: &Symbols, id: SymbolId) -> Option<Named> {
    let (at, name, field) = symbols.first_gap(id)?;
    Some(Named {
        part: Part::Row,
        owner: symbols.content(id)?.name.to_string(),
        name: name.into(),
        lacking: field.map(String::from),
        number: u32::try_from(at).ok()?,
    })
}

/// What `reason`, given of the declaration `id`, is about.
pub(crate) fn about(symbols: &Symbols, id: SymbolId, reason: &Reason) -> Option<Named> {
    let (part, number) = match *reason {
        Reason::Finding(Code::MissingValue) => return gap(symbols, id),
        Reason::TableContent { field, at, .. } if field => (Part::Field, at),
        Reason::TableContent { at, .. } => (Part::Row, at),
        Reason::StateContent { state, .. } => (Part::State, state.checked_add(1)?),
        _ => return None,
    };
    let content = symbols.content(id)?;
    let index = usize::try_from(number.checked_sub(1)?).ok()?;
    let name = match (part, &content.what) {
        (Part::Row, Held::Table(table)) => &table.rows.get(index)?.name,
        (Part::Field, Held::Table(table)) => &symbols.structure(table.of)?.fields.get(index)?.name,
        (Part::State, Held::StateTree(tree)) => &tree.states.get(index)?.name,
        _ => return None,
    };
    Some(Named {
        part,
        owner: content.name.to_string(),
        name: name.to_string(),
        lacking: None,
        number,
    })
}

/// What a finding says: of a table that lacks a value, with where it lacks it.
pub(crate) fn finding_words(held: &Diagnostic, symbols: &Symbols) -> String {
    let said = held.code.message();
    let table = held.symbol.filter(|_| held.code == Code::MissingValue);
    match table.and_then(|id| gap(symbols, id)) {
        Some(named) => [said, &named.in_brackets()].concat(),
        None => said.into(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use visual::authoring::{PortDraft, Refactor};
    use visual::graph::{DataType, Literal, SymbolId};
    use visual::semantic::{Held, Row, Table};

    /// A table of one row, `Hero`, whose field `which` has no value: an
    /// enumeration without cases has none a default could be.
    pub(crate) fn unfinished<E: From<&'static str>>(
        mut commit: impl FnMut(&Refactor) -> Result<Option<SymbolId>, E>,
    ) -> Result<SymbolId, E> {
        let kind = commit(&Refactor::CreateEnumeration)?.ok_or("no enumeration")?;
        let of = commit(&Refactor::CreateStructure)?.ok_or("no structure")?;
        let field = PortDraft {
            id: None,
            name: "which".into(),
            default: Literal::Absent(DataType::Enum(kind)),
        };
        commit(&Refactor::SetFields {
            id: of,
            fields: vec![field],
        })?;
        let table = commit(&Refactor::CreateTable(of))?.ok_or("no table")?;
        let value = Literal::Record {
            of,
            fields: Vec::new().into(),
        };
        let what = Box::new(Held::Table(Table {
            of,
            rows: vec![Row {
                name: "Hero".into(),
                value,
            }],
            source: Default::default(),
        }));
        commit(&Refactor::SetContent { id: table, what })?;
        Ok(table)
    }
}
