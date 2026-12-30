//! A number read from a cell of a table of the game, written `@Table.Row.column`
//! where a query or a tree would hold the number itself. The compiler puts the
//! number there; the table stays the only place that says it.

mod visit;

const MAX_PART: usize = 64;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CellRef {
    pub table: Box<str>,
    pub row: Box<str>,
    pub column: Box<str>,
}

impl CellRef {
    /// The cell `text` names, or none when it is not one.
    #[must_use]
    pub fn of(text: &str) -> Option<Self> {
        let mut parts = text.trim().strip_prefix('@')?.split('.');
        let mut part = || {
            let held = parts.next().filter(|held| !held.is_empty())?;
            let plain = held
                .chars()
                .all(|at| !at.is_whitespace() && !at.is_control() && at != '"' && at != '@');
            (plain && held.chars().count() <= MAX_PART).then(|| Box::<str>::from(held))
        };
        let (table, row, column) = (part()?, part()?, part()?);
        parts
            .next()
            .is_none()
            .then_some(Self { table, row, column })
    }

    #[must_use]
    pub fn shown(&self) -> String {
        ["@", &self.table, ".", &self.row, ".", &self.column].concat()
    }
}
