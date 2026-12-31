//! One row of a table, changed on the content as it is held and committed by
//! the refactors that `set_content` and the table of the editor commit. Each
//! edit leaves the edit of that row that takes it back.

use super::super::contract::{Code, Refusal, object, text};
use super::super::params::{Params, wrong};
use super::batch::{Batch, Made, missing};
use super::symbols::literal;
use builder::Json;
use visual::authoring::{Refactor, across};
use visual::document::literal_text;
use visual::graph::{Literal, SymbolId};
use visual::semantic::{Held, Port, Row, Table};

/// The values of cells by their columns. `None` is one that goes back to the
/// default of its column.
type Cells = Vec<(SymbolId, Option<Literal>)>;

pub(super) fn symbol(id: SymbolId) -> Json {
    Json::Number(id.number().to_string().into())
}

/// A table and the columns of its rows.
struct Rows {
    id: SymbolId,
    table: Table,
    columns: Vec<Port>,
}

impl Rows {
    fn find(&self, name: &str) -> Result<usize, Refusal> {
        let found = self.table.rows.iter().position(|row| &*row.name == name);
        found.ok_or_else(|| missing(&["row `", name, "` in that table"].concat()))
    }

    /// Where a row goes: before the one `before` names, or at the end for `null`.
    fn place(&self, before: &Json) -> Result<usize, Refusal> {
        match before {
            Json::Null => Ok(self.table.rows.len()),
            Json::Text(name) => self.find(name),
            _ => Err(wrong("before", "the name of a row, or null")),
        }
    }

    /// The row after the one at `at`, as `before` names it.
    fn next(&self, at: usize) -> Json {
        let next = self.table.rows.get(at + 1);
        next.map_or(Json::Null, |row| text(&row.name))
    }

    fn cell(&self, column: &str, value: Json) -> Result<(SymbolId, Option<Literal>), Refusal> {
        let mut columns = self.columns.iter();
        let Some(field) = columns.find(|field| &*field.name == column) else {
            let names: Vec<&str> = self.columns.iter().map(|field| &*field.name).collect();
            let names = names.join("`, `");
            return Err(missing(
                &["column `", column, "`: it has `", &names, "`"].concat(),
            ));
        };
        let unfit = || {
            let example = literal_text(&field.default);
            let why = [
                "Column `",
                column,
                "` takes null or a value written as `",
                &example,
                "`",
            ];
            Refusal::new(Code::EditRefused, why.concat())
        };
        match value {
            Json::Null => Ok((field.id, None)),
            Json::Text(held) => {
                let value = literal(&held).map_err(|_| unfit())?;
                if value.data_type() != field.default.data_type() {
                    return Err(unfit());
                }
                Ok((field.id, Some(value)))
            }
            _ => Err(unfit()),
        }
    }

    fn cells(&self, values: Option<Json>) -> Result<Cells, Refusal> {
        match values {
            None => Ok(Vec::new()),
            Some(Json::Object(members)) => members
                .into_iter()
                .map(|(column, value)| self.cell(&column, value))
                .collect(),
            Some(_) => Err(wrong("values", "an object of columns and their values")),
        }
    }

    /// The column and value of each of `held`, as `values` states them.
    fn stated(&self, held: &[(SymbolId, Option<Literal>)]) -> Json {
        let members = held.iter().filter_map(|(id, value)| {
            let column = self.columns.iter().find(|column| column.id == *id)?;
            let value = value.as_ref();
            let value = value.map_or(Json::Null, |value| text(&literal_text(value)));
            Some((String::from(&*column.name), value))
        });
        Json::Object(members.collect())
    }

    /// Give the row at `at` those cells, and answer what it held of them.
    fn write(&mut self, at: usize, cells: Cells) -> Result<Cells, Refusal> {
        let row = self.table.rows.get_mut(at);
        let Some(Literal::Record { fields, .. }) = row.map(|row| &mut row.value) else {
            return Err(Refusal::new(Code::EditRefused, "That row holds no record"));
        };
        let mut held = std::mem::take(fields).into_vec();
        let mut before = Cells::new();
        for (id, value) in cells {
            let found = held.iter().position(|(field, _)| *field == id);
            let old = found.and_then(|at| held.get(at));
            before.push((id, old.map(|(_, value)| value.clone())));
            // A row lists only what differs from the fields of the structure.
            let column = self.columns.iter().find(|column| column.id == id);
            let value = value.filter(|value| column.is_none_or(|held| held.default != *value));
            match (found, value) {
                (Some(at), Some(value)) => {
                    if let Some(cell) = held.get_mut(at) {
                        cell.1 = value;
                    }
                }
                (Some(at), None) => {
                    held.remove(at);
                }
                // A record lists its fields in ascending identity.
                (None, Some(value)) => {
                    let at = held.partition_point(|(field, _)| *field < id);
                    held.insert(at, (id, value));
                }
                (None, None) => {}
            }
        }
        *fields = held.into_boxed_slice();
        Ok(before)
    }

    /// What the row at `at` holds that is not the default of its column.
    fn held(&self, at: usize) -> Cells {
        match self.table.rows.get(at).map(|row| &row.value) {
            Some(Literal::Record { fields, .. }) => fields
                .iter()
                .map(|(id, value)| (*id, Some(value.clone())))
                .collect(),
            _ => Cells::new(),
        }
    }
}

/// What a `set_row` changes of a row.
struct Change {
    cells: Cells,
    name: Option<String>,
    before: Option<Json>,
}

impl Batch<'_> {
    fn rows_of(&self, id: SymbolId) -> Result<Rows, Refusal> {
        let content = self.held.symbols().content(id);
        let Some(Held::Table(table)) = content.map(|held| &held.what) else {
            return Err(Refusal::new(Code::EditRefused, "Only a table has rows"));
        };
        let structure = self.held.symbols().structure(table.of);
        let structure = structure.ok_or_else(|| missing("structure of that table"))?;
        Ok(Rows {
            id,
            table: table.clone(),
            columns: structure.fields.clone(),
        })
    }

    fn rows(&self, params: &mut Params) -> Result<Rows, Refusal> {
        self.rows_of(self.declared(params)?)
    }

    fn put_rows(&mut self, rows: Rows) -> Result<(), Refusal> {
        let what = Box::new(Held::Table(rows.table));
        self.settle(&Refactor::SetContent { id: rows.id, what })
    }

    pub(super) fn add_row(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let mut rows = self.rows(&mut params)?;
        let name = params.text("row")?;
        let cells = rows.cells(params.take("values"))?;
        let before = params.take("before");
        let before = Option::into_iter(before).fold(Json::Null, |_, held| held);
        params.end()?;
        let at = rows.place(&before)?;
        let value = Literal::Record {
            of: rows.table.of,
            fields: Box::default(),
        };
        let row = Row {
            name: name.as_str().into(),
            value,
        };
        rows.table.rows.insert(at, row);
        rows.write(at, cells)?;
        let id = rows.id;
        self.put_rows(rows)?;
        self.inverse.push(object([
            ("op", text("remove_row")),
            ("symbol", symbol(id)),
            ("row", text(&name)),
        ]));
        Ok(Made::default())
    }

    pub(super) fn remove_row(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let mut rows = self.rows(&mut params)?;
        let name = params.text("row")?;
        params.end()?;
        let at = rows.find(&name)?;
        let back = object([
            ("op", text("add_row")),
            ("symbol", symbol(rows.id)),
            ("row", text(&name)),
            ("values", rows.stated(&rows.held(at))),
            ("before", rows.next(at)),
        ]);
        rows.table.rows.remove(at);
        self.put_rows(rows)?;
        self.inverse.push(back);
        Ok(Made::default())
    }

    pub(super) fn set_row(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let rows = self.rows(&mut params)?;
        let row = params.text("row")?;
        let change = Change {
            cells: rows.cells(params.take("values"))?,
            name: params.optional_text("name")?,
            before: params.take("before"),
        };
        params.end()?;
        self.change_row(rows, row, change)
    }

    pub(super) fn set_cell(&mut self, mut params: Params) -> Result<Made, Refusal> {
        let rows = self.rows(&mut params)?;
        let row = params.text("row")?;
        let column = params.text("column")?;
        let value = params.given("value")?;
        params.end()?;
        let change = Change {
            cells: Vec::from([rows.cell(&column, value)?]),
            name: None,
            before: None,
        };
        self.change_row(rows, row, change)
    }

    fn change_row(&mut self, mut rows: Rows, row: String, change: Change) -> Result<Made, Refusal> {
        let at = rows.find(&row)?;
        let renamed = change.name.filter(|name| *name != row);
        if let Some(name) = &renamed {
            // The rename of the editor: what names the row goes on naming it.
            let calculations = across::calculations(std::slice::from_ref(&self.held));
            self.refactor(&Refactor::RenameRow {
                table: rows.id,
                row: at,
                name: name.as_str().into(),
                calculations,
            })?;
            rows = self.rows_of(rows.id)?;
        }
        let now = renamed.as_ref().map_or(row.as_str(), String::as_str);
        let at = rows.find(now)?;
        let next = rows.next(at);
        let old = rows.write(at, change.cells)?;
        let mut back = Vec::from([
            ("op", text("set_row")),
            ("symbol", symbol(rows.id)),
            ("row", text(now)),
        ]);
        if !old.is_empty() {
            back.push(("values", rows.stated(&old)));
        }
        if renamed.is_some() {
            back.push(("name", text(&row)));
        }
        if let Some(before) = change.before {
            let moved = rows.table.rows.remove(at);
            let to = rows.place(&before)?;
            rows.table.rows.insert(to, moved);
            back.push(("before", next));
        }
        let back = back.into_iter();
        let back = back.map(|(name, held)| (String::from(name), held));
        let back = Json::Object(back.collect());
        self.put_rows(rows)?;
        self.inverse.push(back);
        Ok(Made::default())
    }
}
