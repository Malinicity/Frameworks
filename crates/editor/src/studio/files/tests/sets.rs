//! Save All over several documents that already have files.

use super::*;
use crate::storage::journal::Recovered;
use std::path::PathBuf;

/// Two saved documents, both with unsaved changes, and their files as saved.
struct Both {
    editor: Editor,
    files: [PathBuf; 2],
    saved: [String; 2],
}

fn both() -> Result<Both, Box<dyn Error>> {
    let mut editor = Editor::new()?;
    editor.save_as("Player");
    editor.settle();
    editor.command(F::New);
    editor.settle();
    editor.add();
    editor.save_as("Enemy");
    editor.settle();
    let keys: Vec<u64> = editor
        .studio
        .workspace
        .documents()
        .iter()
        .map(|document| document.key())
        .collect();
    for key in keys {
        editor.studio.workspace.activate(key);
        editor.add();
    }
    let files = [
        editor.scratch.file("Player.fwdoc"),
        editor.scratch.file("Enemy.fwdoc"),
    ];
    let [player, enemy] = &files;
    let saved = [fs::read_to_string(player)?, fs::read_to_string(enemy)?];
    Ok(Both {
        editor,
        files,
        saved,
    })
}

impl Both {
    fn dirty(&self) -> usize {
        let documents = self.editor.studio.workspace.documents().iter();
        documents.filter(|document| document.is_dirty()).count()
    }
}

#[test]
fn modified_documents_are_published_by_one_operation() -> Outcome {
    let mut both = both()?;
    assert_eq!(both.dirty(), 2);
    both.editor.command(F::SaveAll);
    assert_eq!(both.editor.studio.files.pending.len(), 1);
    both.editor.step();
    let [player, enemy] = &both.files;
    let [player_before, enemy_before] = &both.saved;
    assert_ne!(&fs::read_to_string(player)?, player_before);
    assert_ne!(&fs::read_to_string(enemy)?, enemy_before);
    both.editor.settle();
    assert_eq!(both.dirty(), 0);
    Ok(())
}

#[test]
fn one_file_changed_by_another_program_leaves_every_document_unsaved() -> Outcome {
    let mut both = both()?;
    let [player, enemy] = both.files.clone();
    let external = both.saved[1].clone() + "\n";
    fs::write(&enemy, &external)?;
    both.editor.command(F::SaveAll);
    both.editor.step();
    let [player_before, _] = &both.saved;
    assert_eq!(&fs::read_to_string(&player)?, player_before);
    assert_eq!(fs::read_to_string(&enemy)?, external);
    both.editor.settle();
    assert_eq!(both.dirty(), 2);
    assert!(matches!(
        both.editor.dialog(),
        Some(Dialog::Conflict { .. })
    ));
    Ok(())
}

#[test]
fn a_document_in_a_set_cannot_be_saved_again_until_the_set_reports() -> Outcome {
    let mut both = both()?;
    both.editor.command(F::SaveAll);
    both.editor.command(F::Save);
    assert_eq!(both.editor.studio.files.pending.len(), 1);
    assert_eq!(
        both.editor.studio.status,
        "A save of this document is already in progress"
    );
    both.editor.settle();
    assert_eq!(both.dirty(), 0);
    Ok(())
}

#[test]
fn a_set_whose_worker_is_lost_releases_its_documents() -> Outcome {
    let mut both = both()?;
    both.editor.command(F::SaveAll);
    both.editor.lose();
    both.editor.settle();
    assert_eq!(both.dirty(), 2);
    assert!(matches!(both.editor.dialog(), Some(Dialog::Notice { .. })));
    both.editor.act(Action::Cancel);
    both.editor.command(F::SaveAll);
    both.editor.settle();
    assert_eq!(both.dirty(), 0);
    Ok(())
}

#[test]
fn a_conflict_found_at_startup_is_put_in_front_of_the_user() -> Outcome {
    let mut editor = Editor::new()?;
    let path = editor.scratch.file("Enemy.fwdoc");
    editor.act(Action::Journals(Vec::from([Recovered::Conflicted {
        path,
        kept: Vec::new(),
    }])));
    let Some(Dialog::Notice { title, .. }) = editor.dialog() else {
        return Err(Box::new(Failure("nothing was shown")));
    };
    assert_eq!(*title, "An interrupted save could not be finished");
    Ok(())
}

#[test]
fn a_set_finished_at_startup_is_said() -> Outcome {
    let mut editor = Editor::new()?;
    let path = editor.scratch.file("Enemy.fwdoc");
    let finished = Recovered::Completed(Vec::from([path]));
    editor.act(Action::Journals(Vec::from([finished])));
    assert_eq!(
        editor.studio.status,
        "A save that was interrupted has been finished"
    );
    Ok(())
}

#[test]
fn every_problem_found_at_startup_is_put_in_front_of_the_user() -> Outcome {
    let mut editor = Editor::new()?;
    let conflicted = |name: &str| Recovered::Conflicted {
        path: editor.scratch.file(name),
        kept: Vec::new(),
    };
    let outcomes = Vec::from([
        conflicted("Enemy.fwdoc"),
        conflicted("Player.fwdoc"),
        Recovered::Foreign(editor.scratch.file("9.fwjournal")),
    ]);
    editor.act(Action::Journals(outcomes));
    for name in ["Enemy.fwdoc", "Player.fwdoc", "9.fwjournal"] {
        let Some(Dialog::Notice { path, .. }) = editor.dialog() else {
            return Err(Box::new(Failure("a problem was not shown")));
        };
        assert!(path.ends_with(name), "{path} is not about {name}");
        editor.act(Action::Cancel);
    }
    assert!(editor.dialog().is_none());
    Ok(())
}

#[test]
fn a_problem_found_while_a_decision_is_open_waits_for_it() -> Outcome {
    let mut editor = Editor::new()?;
    editor.command(F::SaveAs);
    assert!(matches!(editor.dialog(), Some(Dialog::Browse(_))));
    let path = editor.scratch.file("Enemy.fwdoc");
    editor.act(Action::Journals(Vec::from([Recovered::Unreadable(path)])));
    assert!(matches!(editor.dialog(), Some(Dialog::Browse(_))));
    editor.act(Action::Cancel);
    assert!(matches!(editor.dialog(), Some(Dialog::Notice { .. })));
    Ok(())
}
