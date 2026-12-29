//! A project of two documents of which one is closed: what uses a declaration,
//! and its new name in both files or in none.

use super::*;
use crate::studio::contents::{Msg as Content, RowMsg};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::files::GraphCommand;
use crate::studio::navigate::Nav;
use std::path::PathBuf;
use visual::graph::{Kind, Literal, SymbolId};

struct Pair {
    editor: Editor,
    files: [PathBuf; 2],
    health: SymbolId,
}

fn pair() -> Result<Pair, Box<dyn Error>> {
    let mut editor = Editor::new()?;
    editor.command(F::New);
    let act = |editor: &mut Editor, act: Act| editor.send(Message::Declare(act));
    let selected = |editor: &Editor| editor.studio.declarations.selected().ok_or("nothing");
    act(&mut editor, Act::Create(NewSymbol::Class));
    let class = selected(&editor)?;
    act(&mut editor, Act::Name(String::from("Stats")));
    act(&mut editor, Act::CommitName);
    act(&mut editor, Act::Create(NewSymbol::ClassMember(class)));
    let health = selected(&editor)?;
    act(&mut editor, Act::Name(String::from("health")));
    act(&mut editor, Act::CommitName);
    editor.save_as("Stats");
    editor.settle();
    let source = editor.studio.workspace.document().ok_or("no document")?;
    let (key, id) = (source.key(), source.id());
    editor.command(F::New);
    act(&mut editor, Act::Import(id, Some(class)));
    let import = selected(&editor)?;
    act(&mut editor, Act::TakeMembers(import));
    let hero = editor.studio.workspace.document().ok_or("no document")?;
    let taken = hero.authoring().symbols().import(import);
    let taken = taken.and_then(|import| import.members.first());
    let taken = taken.ok_or("nothing was taken")?.id;
    act(&mut editor, Act::Place(Kind::Get(taken)));
    editor.save_as("Hero");
    editor.settle();
    editor.command(F::Close);
    editor.settle();
    editor.studio.workspace.activate(key);
    editor
        .studio
        .choose_project(Some(editor.scratch.path().to_path_buf()));
    act(&mut editor, Act::Select(health));
    let files = ["Stats.fwdoc", "Hero.fwdoc"].map(|name| editor.scratch.file(name));
    Ok(Pair {
        editor,
        files,
        health,
    })
}

impl Pair {
    fn rename(&mut self) -> Outcome {
        let name = Message::Declare(Act::Name(String::from("life")));
        self.editor.send(name);
        self.editor.send(Message::Nav(Nav::Rename));
        let Some(Dialog::Spread(spread)) = self.editor.dialog() else {
            return Err("nothing was asked".into());
        };
        let documents: Vec<(&str, bool)> = spread.documents().collect();
        assert_eq!(documents, [("Stats", true), ("Hero", false)]);
        Ok(())
    }

    fn texts(&self) -> Result<[String; 2], Box<dyn Error>> {
        let [stats, hero] = &self.files;
        Ok([fs::read_to_string(stats)?, fs::read_to_string(hero)?])
    }
}

#[test]
fn what_a_closed_document_uses_is_found_and_opened() -> Outcome {
    let mut pair = pair()?;
    let open = pair.editor.documents();
    pair.editor.send(Message::Nav(Nav::Uses(pair.health)));
    let labels: Vec<_> = { pair.editor.studio.search_hits().iter() }
        .map(|hit| hit.label.as_str())
        .collect();
    assert_eq!(labels.len(), 1, "{labels:?}");
    assert!(labels.iter().all(|label| label.contains("Hero")));
    pair.editor.send(Message::Nav(Nav::Reveal(0)));
    pair.editor.settle();
    assert_eq!(pair.editor.documents(), open + 1);
    Ok(())
}

#[test]
fn a_name_changes_in_every_file_of_the_project() -> Outcome {
    let mut pair = pair()?;
    pair.rename()?;
    pair.editor.act(Action::Confirm);
    pair.editor.settle();
    for text in pair.texts()? {
        assert!(
            text.contains("\"life\"") && !text.contains("\"health\""),
            "{text}"
        );
    }
    let mut open = pair.editor.studio.workspace.documents().iter();
    assert!(open.all(|held| !held.is_dirty()));
    Ok(())
}

#[test]
fn a_file_changed_by_another_program_leaves_the_name_in_none() -> Outcome {
    let mut pair = pair()?;
    pair.rename()?;
    let [_, hero] = &pair.files;
    fs::write(hero, fs::read_to_string(hero)? + "\n")?;
    let before = pair.texts()?;
    pair.editor.act(Action::Confirm);
    pair.editor.step();
    assert_eq!(pair.texts()?, before);
    let open = pair.editor.studio.workspace.documents().iter();
    assert_eq!(open.filter(|held| held.is_dirty()).count(), 2);
    Ok(())
}

/// The `Calculation` of every row of `Change` in the open documents.
fn calculations(editor: &Editor) -> Vec<String> {
    let documents = editor.studio.workspace.documents().iter();
    let mut found = Vec::new();
    for symbols in documents.map(|held| held.authoring().symbols()) {
        for table in symbols.contents.iter().filter_map(|held| held.table()) {
            let structure = symbols.structure(table.of);
            let port = structure
                .filter(|held| *held.name == *"Change")
                .and_then(|held| held.fields.iter().find(|port| *port.name == *"Calculation"));
            let cells = port.into_iter().flat_map(|port| {
                let rows = table.rows.iter();
                rows.map(|row| port.in_row(&row.value))
            });
            found.extend(cells.filter_map(|cell| match cell {
                Literal::Text(text) => Some(text.to_string()),
                _ => None,
            }));
        }
    }
    found
}

/// A project of a function `half` in `Math`, shown, and a closed `Rules` whose row
/// of `Change` names it as its calculation.
fn calculated() -> Result<(Editor, SymbolId), Box<dyn Error>> {
    let mut editor = Editor::new()?;
    let act = |editor: &mut Editor, act: Act| editor.send(Message::Declare(act));
    let selected = |editor: &Editor| editor.studio.declarations.selected().ok_or("nothing");
    editor.command(F::New);
    act(&mut editor, Act::Create(NewSymbol::Function));
    let function = selected(&editor)?;
    act(&mut editor, Act::Name(String::from("half")));
    act(&mut editor, Act::CommitName);
    editor.save_as("Math");
    editor.settle();
    let math = editor
        .studio
        .workspace
        .document()
        .ok_or("no document")?
        .key();
    editor.command(F::New);
    act(&mut editor, Act::Create(NewSymbol::Rules));
    let rules = editor.studio.workspace.document().ok_or("no document")?;
    let symbols = rules.authoring().symbols();
    let found = symbols.contents.iter().find_map(|content| {
        let of = symbols.structure(content.table()?.of)?;
        let field = of.fields.iter().find(|port| *port.name == *"Calculation")?;
        (*of.name == *"Change").then_some((content.id, field.id))
    });
    let (table, field) = found.ok_or("no table of changes")?;
    act(&mut editor, Act::Select(table));
    let row = |editor: &mut Editor, message| {
        editor.send(Message::Content(Content::Rows(message)));
    };
    row(&mut editor, RowMsg::Add);
    row(&mut editor, RowMsg::Pick(field, String::from("half")));
    assert_eq!(calculations(&editor), ["half"]);
    editor.save_as("Rules");
    editor.settle();
    editor.command(F::Close);
    editor.settle();
    editor.studio.workspace.activate(math);
    editor
        .studio
        .choose_project(Some(editor.scratch.path().to_path_buf()));
    act(&mut editor, Act::Select(function));
    Ok((editor, function))
}

#[test]
fn a_function_renamed_from_its_graph_tab_is_renamed_in_the_cells_of_the_project() -> Outcome {
    let (mut editor, function) = calculated()?;
    let symbols = editor.studio.workspace.document().ok_or("no document")?;
    let held = symbols.authoring().symbols().function(function);
    let graph = held.ok_or("no function")?.graph;
    let tab = editor.studio.workspace.active.with_graph(graph);
    editor.act(Action::Graph(GraphCommand::Rename(Some(tab))));
    editor.act(Action::Name(String::from("third")));
    editor.act(Action::Submit);
    assert!(editor.dialog().is_none(), "{}", editor.studio.status);
    assert_eq!(calculations(&editor), ["third"], "{}", editor.studio.status);
    editor.send(Message::Undo);
    assert_eq!(calculations(&editor), ["half"]);
    Ok(())
}

#[test]
fn a_name_changed_in_the_project_is_changed_in_the_cells_of_a_closed_document() -> Outcome {
    let (mut editor, _) = calculated()?;
    editor.send(Message::Declare(Act::Name(String::from("third"))));
    editor.send(Message::Nav(Nav::Rename));
    let Some(Dialog::Spread(spread)) = editor.dialog() else {
        return Err("nothing was asked".into());
    };
    let documents: Vec<(&str, bool)> = spread.documents().collect();
    assert_eq!(documents, [("Math", true), ("Rules", false)]);
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(calculations(&editor), ["third"], "{}", editor.studio.status);
    let rules = fs::read_to_string(editor.scratch.file("Rules.fwdoc"))?;
    assert!(
        rules.contains("\"third\"") && !rules.contains("\"half\""),
        "{rules}"
    );
    Ok(())
}

#[test]
fn what_a_closed_document_uses_is_not_deleted_and_its_uses_are_listed() -> Outcome {
    let mut pair = pair()?;
    let delete = Message::Declare(Act::Delete(pair.health));
    pair.editor.send(delete);
    let hits = pair.editor.studio.search_hits().iter();
    let labels: Vec<_> = hits.map(|hit| hit.label.as_str()).collect();
    let said = |label: &&str| label.starts_with("health is used by ") && label.contains("Hero");
    assert!(!labels.is_empty() && labels.iter().all(said), "{labels:?}");
    assert!(pair.editor.studio.status.contains("nothing was deleted"));
    assert!(pair.editor.dialog().is_none());
    let held = pair
        .editor
        .studio
        .workspace
        .document()
        .ok_or("no document")?;
    let symbols = held.authoring().symbols();
    assert!(symbols.variables.iter().any(|held| held.id == pair.health));
    Ok(())
}
