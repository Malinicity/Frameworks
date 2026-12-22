//! Save All over several documents that already have files.

use super::*;
use crate::storage::journal::Recovered;
use crate::studio::Command;
use crate::studio::files::Unfinished;
use crate::studio::welcome::{Msg, Request};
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

/// A journal this installation did not write, over two saved documents:
/// Player.fwdoc would be replaced with the content of Enemy.fwdoc.
struct Strange {
    editor: Editor,
    player: PathBuf,
    journal: PathBuf,
    before: String,
    after: String,
}

fn strange() -> Result<Strange, Box<dyn Error>> {
    let mut editor = Editor::new()?;
    editor.save_as("Player");
    editor.settle();
    editor.command(F::New);
    editor.settle();
    editor.add();
    editor.save_as("Enemy");
    editor.settle();
    let player = editor.scratch.file("Player.fwdoc");
    let before = fs::read_to_string(&player)?;
    let after = fs::read_to_string(editor.scratch.file("Enemy.fwdoc"))?;
    let staged = editor.scratch.file(".Player.fwdoc.7.tmp");
    fs::write(&staged, &after)?;
    let journals = editor.scratch.file("journals");
    fs::create_dir_all(&journals)?;
    crate::storage::tests::recovery::forge_as(
        None,
        &journals,
        &player,
        &staged,
        before.as_bytes(),
        after.as_bytes(),
    )?;
    let journal = journals.join("1.fwjournal");
    drop(editor.studio.recover_sets());
    editor.settle();
    Ok(Strange {
        editor,
        player,
        journal,
        before,
        after,
    })
}

#[test]
fn a_record_that_cannot_show_where_it_came_from_asks_before_replacing_anything() -> Outcome {
    let strange = strange()?;
    let Some(Dialog::Unproven { files, .. }) = strange.editor.dialog() else {
        return Err(Box::new(Failure("the user was not asked")));
    };
    assert_eq!(files, std::slice::from_ref(&strange.player));
    assert_eq!(fs::read_to_string(&strange.player)?, strange.before);
    Ok(())
}

#[test]
fn deciding_later_leaves_the_record_to_be_asked_again() -> Outcome {
    let mut strange = strange()?;
    strange.editor.act(Action::Cancel);
    strange.editor.settle();
    assert!(strange.editor.dialog().is_none());
    assert!(strange.journal.exists());
    assert_eq!(fs::read_to_string(&strange.player)?, strange.before);
    drop(strange.editor.studio.recover_sets());
    strange.editor.settle();
    assert!(matches!(
        strange.editor.dialog(),
        Some(Dialog::Unproven { .. })
    ));
    Ok(())
}

#[test]
fn enter_alone_never_replaces_the_files() -> Outcome {
    let mut strange = strange()?;
    strange.editor.act(Action::Default);
    strange.editor.settle();
    assert!(matches!(
        strange.editor.dialog(),
        Some(Dialog::Unproven { .. })
    ));
    assert_eq!(fs::read_to_string(&strange.player)?, strange.before);
    Ok(())
}

#[test]
fn allowing_it_finishes_the_set() -> Outcome {
    let mut strange = strange()?;
    strange.editor.act(Action::Confirm);
    strange.editor.settle();
    assert!(strange.editor.dialog().is_none());
    assert_eq!(fs::read_to_string(&strange.player)?, strange.after);
    assert!(!strange.journal.exists());
    assert_eq!(
        strange.editor.studio.status,
        "An interrupted save was finished because you allowed it"
    );
    Ok(())
}

#[test]
fn a_record_that_changed_while_the_question_was_open_is_asked_again() -> Outcome {
    let mut strange = strange()?;
    let Some(Dialog::Unproven { seal: shown, .. }) = strange.editor.dialog() else {
        return Err(Box::new(Failure("the user was not asked")));
    };
    let shown = *shown;
    // The record is rewritten, as perfect as the first, to ask for something else.
    let other = crate::storage::tests::text("SomethingElse")?;
    let staged = strange.editor.scratch.file(".Player.fwdoc.7.tmp");
    fs::write(&staged, &other)?;
    crate::storage::tests::recovery::forge_as(
        None,
        strange
            .journal
            .parent()
            .ok_or(Failure("the record has no folder"))?,
        &strange.player,
        &staged,
        strange.before.as_bytes(),
        other.as_bytes(),
    )?;
    strange.editor.act(Action::Confirm);
    strange.editor.settle();
    assert_eq!(fs::read_to_string(&strange.player)?, strange.before);
    let Some(Dialog::Unproven { seal, .. }) = strange.editor.dialog() else {
        return Err(Box::new(Failure("the new record was not put to the user")));
    };
    assert_ne!(*seal, shown);
    strange.editor.act(Action::Confirm);
    strange.editor.settle();
    assert_eq!(fs::read_to_string(&strange.player)?, other);
    Ok(())
}

#[test]
fn setting_it_aside_replaces_nothing_and_is_not_asked_again() -> Outcome {
    let mut strange = strange()?;
    strange.editor.act(Action::Discard);
    strange.editor.settle();
    assert!(strange.editor.dialog().is_none());
    assert!(!strange.journal.exists());
    assert!(strange.journal.with_extension("reported").exists());
    assert_eq!(fs::read_to_string(&strange.player)?, strange.before);
    drop(strange.editor.studio.recover_sets());
    strange.editor.settle();
    assert!(strange.editor.dialog().is_none());
    Ok(())
}

#[test]
fn the_keyboard_reaches_every_choice_and_starts_on_none() -> Outcome {
    let mut strange = strange()?;
    assert_eq!(strange.editor.studio.files.focused(), None);
    let mut reached = Vec::new();
    for _ in 0..3 {
        strange.editor.studio.files.step_focus(false);
        reached.extend(strange.editor.studio.files.focused());
    }
    assert_eq!(
        reached,
        [Control::Discard, Control::Cancel, Control::Confirm]
    );
    Ok(())
}

#[test]
fn a_change_of_files_that_cannot_be_settled_is_told_when_its_recovery_is_asked()
-> Result<(), Box<dyn Error>> {
    let mut editor = Editor::new()?;
    let game = editor.scratch.file("game");
    std::fs::create_dir(&game)?;
    std::fs::write(game.join("project.godot"), "config_version=5\n")?;
    std::fs::write(game.join("top.txt"), "before")?;
    let state = editor.scratch.file("state");
    let batch = crate::storage::resource_tools::Batch {
        files: vec![builder::Replace {
            path: "top.txt".into(),
            before: b"before".to_vec(),
            after: b"after".to_vec(),
        }],
        moves: Vec::new(),
        pairs: Vec::new(),
    };
    // The author saves over the file while it is being written, and the change cannot be undone.
    let cut = crate::storage::resource_tools::apply(&state, &game, &batch, |step| {
        if step == crate::storage::resource_tools::Step::After(0) {
            std::fs::write(game.join("top.txt"), "theirs")?;
            return Err(std::io::Error::other("cut"));
        }
        Ok(())
    });
    assert!(cut.is_err());
    editor.studio.build.store = Some(state.join("builds"));
    editor.act(Action::Hub(Msg::Ask(Request::OpenFolder(game))));
    editor.settle();
    editor.act(Action::Hub(Msg::Recover));
    editor.settle();
    let told = editor
        .studio
        .build
        .lines
        .last()
        .map(|line| line.text.clone());
    assert!(told.is_some_and(|text| text.contains("top.txt")));
    assert_eq!(editor.studio.status, "Recovery required · see Output");
    Ok(())
}

#[test]
fn an_interrupted_save_is_offered_and_finished_only_when_asked() -> Outcome {
    let strange = strange()?;
    let Strange {
        mut editor,
        player,
        journal,
        before,
        ..
    } = strange;
    editor.act(Action::Cancel);
    // As a start sees it.
    let mut editor = Editor::over(editor.scratch)?;
    drop(editor.studio.look_for_sets());
    editor.settle();
    assert_eq!(editor.studio.unfinished_saves(), Unfinished::Waiting);
    assert!(editor.dialog().is_none());
    assert!(journal.exists());
    assert_eq!(fs::read_to_string(&player)?, before);
    assert!(
        Command::File(F::RecoverSaves)
            .message(&editor.studio)
            .is_some()
    );
    editor.command(F::RecoverSaves);
    assert_eq!(editor.studio.unfinished_saves(), Unfinished::Recovering);
    editor.settle();
    assert!(matches!(editor.dialog(), Some(Dialog::Unproven { .. })));
    assert_eq!(editor.studio.unfinished_saves(), Unfinished::Waiting);
    editor.act(Action::Confirm);
    editor.settle();
    assert_eq!(editor.studio.unfinished_saves(), Unfinished::Nothing);
    assert!(
        Command::File(F::RecoverSaves)
            .message(&editor.studio)
            .is_none()
    );
    Ok(())
}

#[test]
fn a_lost_look_or_recovery_is_said_and_never_means_nothing_is_waiting() -> Outcome {
    let mut editor = Editor::new()?;
    drop(editor.studio.look_for_sets());
    editor.lose();
    assert_eq!(editor.studio.unfinished_saves(), Unfinished::Unknown);
    assert!(matches!(editor.dialog(), Some(Dialog::Notice { .. })));
    editor.act(Action::Cancel);

    editor.command(F::RecoverSaves);
    editor.lose();
    let Some(Dialog::Notice { title, .. }) = editor.dialog() else {
        return Err(Box::new(Failure("the loss was not said")));
    };
    assert_eq!(*title, "Interrupted saves could not be checked");
    Ok(())
}
