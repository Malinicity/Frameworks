//! Columns and rows changed in the window, and a closed document of the project
//! that reads them as `@Table.Row.column`.

use super::*;
use crate::studio::contents::{Msg as Content, RowMsg, RowPart};
use crate::studio::declare::{Act, NewSymbol, PortEdit};
use visual::authoring::Refactor;
use visual::graph::{DataType, SymbolId};
use visual::semantic::{Held, Query, QueryField};

const RADIUS: &str = "@Ranges.Melee.radius";

struct Ranges {
    editor: Editor,
    of: SymbolId,
}

fn declare(editor: &mut Editor, act: Act) {
    editor.send(Message::Declare(act));
}

fn selected(editor: &Editor) -> Result<SymbolId, Failure> {
    let held = editor.studio.declarations.selected();
    held.ok_or(Failure("nothing is selected"))
}

fn named(editor: &mut Editor, name: &str) {
    declare(editor, Act::Name(String::from(name)));
    declare(editor, Act::CommitName);
}

/// A query of its own document that reads the radius of the row `Melee`.
fn reader(editor: &mut Editor) -> Outcome {
    editor.command(F::New);
    declare(editor, Act::Create(NewSymbol::Query));
    let id = selected(editor)?;
    let mut query = Query::default();
    for (field, text) in [
        (QueryField::Generator, "annulus"),
        (QueryField::Number(0), RADIUS),
    ] {
        let set = query.set(field, text);
        set.map_err(|_| Failure("the query refuses the value"))?;
    }
    let what = Box::new(Held::Query(query));
    let key = editor.studio.workspace.active.document();
    let held = editor.studio.workspace.document();
    let held = held.ok_or(Failure("no document"))?;
    let plan = held.plan(&Refactor::SetContent { id, what });
    let plan = plan.map_err(|error| Failure(error.message()))?;
    let done = editor.studio.workspace.commit(key, plan);
    done.map_err(|error| Failure(error.message()))?;
    editor.save_as("Readers");
    editor.settle();
    editor.command(F::Close);
    editor.settle();
    Ok(())
}

/// The table `Ranges` with the columns `radius` and `pause` and the row `Melee`,
/// read by a closed document, with its structure selected.
fn ranges() -> Result<Ranges, Box<dyn Error>> {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    declare(&mut editor, Act::Create(NewSymbol::Structure));
    let of = selected(&editor)?;
    named(&mut editor, "Range");
    for (at, name) in ["radius", "pause"].into_iter().enumerate() {
        declare(&mut editor, Act::Port(false, PortEdit::Add));
        let name = PortEdit::Name(at, String::from(name));
        declare(&mut editor, Act::Port(false, name));
        let ty = PortEdit::Type(at, DataType::Float);
        declare(&mut editor, Act::Port(false, ty));
    }
    declare(&mut editor, Act::ApplySignature);
    declare(&mut editor, Act::Create(NewSymbol::Table(of)));
    named(&mut editor, "Ranges");
    editor.send(Message::Content(Content::Rows(RowMsg::Add)));
    let name = RowMsg::Type(RowPart::Name, String::from("Melee"));
    editor.send(Message::Content(Content::Rows(name)));
    let commit = RowMsg::Commit(RowPart::Name);
    editor.send(Message::Content(Content::Rows(commit)));
    editor.save_as("Tables");
    editor.settle();
    let key = editor.studio.workspace.active.document();
    reader(&mut editor)?;
    editor.studio.workspace.activate(key);
    let folder = editor.scratch.path().to_path_buf();
    editor.studio.choose_project(Some(folder));
    declare(&mut editor, Act::Select(of));
    Ok(Ranges { editor, of })
}

impl Ranges {
    /// What the query of the other document reads, when that document is open.
    fn read(&self) -> Option<String> {
        let mut open = self.editor.studio.workspace.documents().iter();
        open.find_map(|held| {
            let mut contents = held.authoring().symbols().contents.iter();
            contents.find_map(|held| match &held.what {
                Held::Query(query) => query.cell(QueryField::Number(0)).map(|cell| cell.shown()),
                _ => None,
            })
        })
    }

    fn columns(&self) -> Result<Vec<String>, Failure> {
        let document = self.editor.studio.workspace.document();
        let symbols = document
            .ok_or(Failure("no document"))?
            .authoring()
            .symbols();
        let held = symbols.structure(self.of).ok_or(Failure("gone"))?;
        let names = held.fields.iter().map(|port| port.name.to_string());
        Ok(names.collect())
    }

    fn apply(&mut self, edits: &[PortEdit]) {
        for edit in edits {
            declare(&mut self.editor, Act::Port(false, edit.clone()));
        }
        declare(&mut self.editor, Act::ApplySignature);
    }
}

fn reads(read: Option<String>, cell: &str) -> Outcome {
    let read = read.ok_or(Failure("the reading document did not follow"))?;
    assert_eq!(read, cell);
    Ok(())
}

#[test]
fn a_new_column_name_reaches_a_closed_document_and_is_undone_in_both() -> Outcome {
    let mut held = ranges()?;
    held.apply(&[PortEdit::Name(0, String::from("reach"))]);
    assert_eq!(held.columns()?, ["reach", "pause"]);
    reads(held.read(), "@Ranges.Melee.reach")?;
    held.editor.send(Message::Undo);
    assert_eq!(held.columns()?, ["radius", "pause"]);
    reads(held.read(), RADIUS)
}

#[test]
fn columns_that_swap_names_are_still_the_ones_read() -> Outcome {
    let mut held = ranges()?;
    held.apply(&[
        PortEdit::Name(0, String::from("pause")),
        PortEdit::Name(1, String::from("radius")),
    ]);
    assert_eq!(held.columns()?, ["pause", "radius"]);
    reads(held.read(), "@Ranges.Melee.pause")
}

#[test]
fn a_column_a_closed_document_reads_is_not_taken_out() -> Outcome {
    let mut held = ranges()?;
    held.apply(&[PortEdit::Remove(0)]);
    assert_eq!(held.columns()?, ["radius", "pause"]);
    assert!(held.editor.dialog().is_none(), "nothing is to be confirmed");
    let hits = held.editor.studio.search_hits().iter();
    let labels: Vec<_> = hits.map(|hit| hit.label.as_str()).collect();
    assert!(
        labels.iter().any(|label| label.contains(RADIUS)),
        "{labels:?}"
    );
    Ok(())
}

#[test]
fn a_row_renamed_by_imported_rows_reaches_a_closed_document() -> Outcome {
    let mut held = ranges()?;
    let written = held.editor.scratch.file("ranges.csv");
    fs::write(written, "name;radius;pause\nClose;0;0\n")?;
    declare(&mut held.editor, Act::Select(held.of));
    let mut contents = held.editor.studio.workspace.document().into_iter();
    let table = contents.find_map(|held| {
        let mut contents = held.authoring().symbols().contents.iter();
        contents
            .find(|held| held.table().is_some())
            .map(|held| held.id)
    });
    let table = table.ok_or(Failure("no table"))?;
    declare(&mut held.editor, Act::Select(table));
    held.editor
        .send(Message::Content(Content::Rows(RowMsg::Import)));
    held.editor.settle();
    held.editor.act(Action::Name(String::from("ranges.csv")));
    held.editor.act(Action::Submit);
    held.editor.settle();
    held.editor.act(Action::Confirm);
    held.editor.settle();
    reads(held.read(), "@Ranges.Close.radius")
}
