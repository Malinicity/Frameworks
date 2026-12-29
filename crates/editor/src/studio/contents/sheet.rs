//! The rows of a table taken from a spreadsheet, shown as what they would
//! change before anything does.

use crate::studio::files::{Dialog, Purpose};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::Path;
use visual::authoring::{Plan, Refactor, StructureError};
use visual::graph::{GraphError, SymbolId};
use visual::semantic::{CellError, Held, Table};

/// More than the most rows with the longest values written by hand.
const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// What a spreadsheet would do to a table.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub key: u64,
    pub table: Box<str>,
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
    pub faults: Vec<CellError>,
    /// Why there is nothing to apply when no cell is wrong.
    pub refused: Option<&'static str>,
    pub plan: Option<Plan>,
}

/// The text of a spreadsheet.
pub fn read(path: &Path) -> Result<String, &'static str> {
    let wrong = |error: std::io::Error| match error.kind() {
        std::io::ErrorKind::NotFound => "The file does not exist.",
        std::io::ErrorKind::PermissionDenied => "Access to the file was denied.",
        _ => "The file could not be read. Close it in other programs and retry.",
    };
    if std::fs::metadata(path).map_err(wrong)?.len() > MAX_BYTES {
        return Err("The file is larger than 8 MiB.");
    }
    let bytes = std::fs::read(path).map_err(wrong)?;
    String::from_utf8(bytes).map_err(|_| "Save the spreadsheet as CSV UTF-8 and choose it again.")
}

impl Sheet {
    fn compare(key: u64, name: &str, now: &Table, then: &Table) -> Self {
        let old: std::collections::BTreeMap<_, _> = now
            .rows
            .iter()
            .map(|row| (&*row.name, &row.value))
            .collect();
        let mut same = 0;
        let mut changed = 0;
        for row in &then.rows {
            match old.get(&*row.name) {
                Some(value) if **value == row.value => same += 1,
                Some(_) => changed += 1,
                None => {}
            }
        }
        let kept = same + changed;
        Self {
            key,
            table: name.into(),
            added: then.rows.len().saturating_sub(kept),
            changed,
            removed: now.rows.len().saturating_sub(kept),
            faults: Vec::new(),
            refused: None,
            plan: None,
        }
    }
}

impl Studio {
    pub(super) fn choose_sheet(&mut self) -> Task<Message> {
        let key = self.workspace.active.document();
        match self.content() {
            Some(content) if content.table().is_some() => {
                let table = content.id;
                self.browse(Purpose::Rows { key, table })
            }
            _ => Task::none(),
        }
    }

    /// Show what the text of a spreadsheet would do to the table it was
    /// chosen for.
    pub(in crate::studio) fn show_sheet(&mut self, key: u64, table: SymbolId, text: &str) {
        let Some(document) = self.workspace.get(key) else {
            self.files.dialog = None;
            return;
        };
        let symbols = document.authoring().symbols();
        let content = symbols.content(table);
        let Some((content, now)) = content.and_then(|held| Some((held, held.table()?))) else {
            self.files.dialog = None;
            self.status = StructureError::MissingSymbol.message();
            return;
        };
        let mut removal = None;
        let mut sheet = match symbols.read_rows(now, text) {
            Ok(rows) => {
                let source = now.source.clone();
                let then = Table {
                    of: now.of,
                    rows,
                    source,
                };
                let mut sheet = Sheet::compare(key, &content.name, now, &then);
                let what = Box::new(Held::Table(then));
                let refactor = Refactor::SetContent { id: table, what };
                match document.plan(&refactor) {
                    Ok(plan) => {
                        sheet.plan = Some(plan);
                        removal = Some(refactor);
                    }
                    Err(StructureError::Graph(GraphError::NoChange)) => {
                        sheet.refused = Some("The table already has these rows.");
                    }
                    Err(error) => sheet.refused = Some(error.message()),
                }
                sheet
            }
            Err(faults) => Sheet {
                faults,
                ..Sheet::compare(key, &content.name, now, now)
            },
        };
        if removal.is_some_and(|refactor| self.kept_by_uses(key, &refactor)) {
            sheet.plan = None;
            sheet.refused = Some("Rows it removes are still used elsewhere; see Search.");
        }
        self.files.dialog = Some(Dialog::Rows(Box::new(sheet)));
    }
}
