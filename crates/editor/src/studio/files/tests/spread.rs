//! A project of two documents of which one is closed: what uses a declaration,
//! and its new name in both files or in none.

use super::*;
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::navigate::Nav;
use std::path::PathBuf;
use visual::graph::{Kind, SymbolId};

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
