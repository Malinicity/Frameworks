//! A table from its creation to its file: rows written by hand and taken from
//! a spreadsheet, and what a change of its structure does to them.

use super::*;
use crate::studio::contents::{Msg, RowMsg, RowPart, Sheet};
use crate::studio::declare::{Act, NewSymbol, PortEdit};
use visual::authoring::Authoring;
use visual::graph::{DataType, SymbolId};
use visual::semantic::{Symbols, Table};

impl Editor {
    fn declared(&self) -> Result<&Symbols, Failure> {
        let document = self.studio.workspace.document();
        let document = document.ok_or(Failure("no document"))?;
        Ok(Authoring::symbols(document.authoring()))
    }

    fn table(&self) -> Result<&Table, Failure> {
        let mut contents = self.declared()?.contents.iter();
        let table = contents.find_map(|held| held.table());
        table.ok_or(Failure("no table"))
    }

    fn declare(&mut self, act: Act) {
        self.send(Message::Declare(act));
    }

    fn rows(&mut self, message: RowMsg) {
        self.send(Message::Content(Msg::Rows(message)));
    }

    fn type_row(&mut self, part: RowPart, text: &str) {
        self.rows(RowMsg::Type(part, String::from(text)));
        self.rows(RowMsg::Commit(part));
    }

    fn selected(&self) -> Result<SymbolId, Failure> {
        let held = self.studio.declarations.selected();
        held.ok_or(Failure("nothing is selected"))
    }

    /// The rows as names and their values in words.
    fn shown(&self) -> Result<Vec<(String, String)>, Failure> {
        let symbols = self.declared()?;
        let rows = self.table()?.rows.iter();
        let shown = rows.map(|row| (row.name.to_string(), symbols.value_text(&row.value)));
        Ok(shown.collect())
    }

    fn import(&mut self, name: &str, text: &str) -> Outcome {
        fs::write(self.scratch.file(name), text)?;
        self.rows(RowMsg::Import);
        self.settle();
        let listed = match self.dialog() {
            Some(Dialog::Browse(held)) => held.entries().iter().any(|entry| entry.name == name),
            _ => false,
        };
        assert!(listed, "the chooser lists spreadsheets");
        self.act(Action::Name(String::from(name)));
        self.act(Action::Submit);
        self.settle();
        Ok(())
    }

    fn sheet(&self) -> Result<&Sheet, Failure> {
        match self.dialog() {
            Some(Dialog::Rows(sheet)) => Ok(sheet),
            _ => Err(Failure("no rows are shown")),
        }
    }
}

fn rows<const N: usize>(rows: [(&str, &str); N]) -> Vec<(String, String)> {
    let rows = rows.iter();
    rows.map(|(name, value)| (String::from(*name), String::from(*value)))
        .collect()
}

#[test]
fn a_table_is_written_imported_changed_and_opened_again() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    editor.declare(Act::Create(NewSymbol::Structure));
    let item = editor.selected()?;
    for (at, (name, ty)) in [("price", DataType::Integer), ("label", DataType::Text)]
        .into_iter()
        .enumerate()
    {
        editor.declare(Act::Port(false, PortEdit::Add));
        editor.declare(Act::Port(false, PortEdit::Name(at, String::from(name))));
        editor.declare(Act::Port(false, PortEdit::Type(at, ty)));
    }
    editor.declare(Act::ApplySignature);
    let fields = &editor
        .declared()?
        .structure(item)
        .ok_or(Failure("gone"))?
        .fields;
    let ids: Vec<_> = fields.iter().map(|field| field.id).collect();
    let [price, label] = ids.as_slice() else {
        return Err(Failure("two fields").into());
    };
    editor.declare(Act::Create(NewSymbol::Table(item)));

    // By hand: a value that is not one stays typed, with the reason.
    editor.rows(RowMsg::Add);
    editor.type_row(RowPart::Name, "sword");
    editor.type_row(RowPart::Cell(*price), "ninety");
    assert!(editor.studio.declarations.error.is_some());
    let typed = &editor.studio.contents.rows;
    let typed = typed.text(RowPart::Cell(*price), String::new);
    assert_eq!(typed, "ninety");
    editor.type_row(RowPart::Cell(*price), "90");
    editor.type_row(RowPart::Cell(*label), "Sword, long");
    editor.rows(RowMsg::Copy);
    let long = "{ price: 90, label: \"Sword, long\" }";
    let written = rows([("sword", long), ("sword 2", long)]);
    assert_eq!(editor.shown()?, written);
    editor.type_row(RowPart::Name, "sword");
    assert!(editor.studio.declarations.error.is_some());
    editor.rows(RowMsg::Remove);

    // A spreadsheet with something wrong changes nothing and says where.
    editor.import("items.csv", "name;price\naxe;x\naxe;2\n")?;
    let faults = editor.sheet()?.faults.iter();
    let faults: Vec<_> = faults
        .map(|held| (held.row, held.column.to_string()))
        .collect();
    let expected = [(2, String::from("price")), (3, String::from("name"))];
    assert_eq!(faults, expected);
    editor.act(Action::Confirm);
    editor.act(Action::Cancel);
    assert_eq!(editor.shown()?, rows([("sword", long)]));

    // One that is right asks first, and one step back undoes it.
    let sheet = "name,label,price\r\nsword,Short,40\r\nbow,,\r\n";
    editor.import("items.csv", sheet)?;
    let held = editor.sheet()?;
    assert_eq!((held.added, held.changed, held.removed), (1, 1, 0));
    assert_eq!(editor.shown()?, rows([("sword", long)]));
    editor.act(Action::Confirm);
    let short = "{ price: 40, label: \"Short\" }";
    assert_eq!(editor.shown()?, rows([("sword", short), ("bow", "{}")]));
    editor.send(Message::Undo);
    assert_eq!(editor.shown()?, rows([("sword", long)]));
    editor.send(Message::Redo);

    // A new field starts as declared. Another type shows what is lost first.
    editor.declare(Act::Select(item));
    editor.declare(Act::Port(false, PortEdit::Add));
    editor.declare(Act::ApplySignature);
    assert_eq!(editor.shown()?, rows([("sword", short), ("bow", "{}")]));
    editor.declare(Act::Port(false, PortEdit::Type(0, DataType::Boolean)));
    editor.declare(Act::ApplySignature);
    let Some(Dialog::Impact { plan, .. }) = editor.dialog() else {
        return Err(Failure("nothing was asked").into());
    };
    let cells = plan.cells().iter();
    let cells: Vec<_> = cells.map(|cell| (&*cell.row, &*cell.field)).collect();
    assert_eq!(cells, [("sword", "price")]);
    editor.act(Action::Confirm);
    let kept = rows([("sword", "{ label: \"Short\" }"), ("bow", "{}")]);
    assert_eq!(editor.shown()?, kept);

    editor.save_as("Items");
    editor.settle();
    editor.command(F::Close);
    editor.open("Items.fwdoc");
    assert_eq!(editor.shown()?, kept);
    Ok(())
}
