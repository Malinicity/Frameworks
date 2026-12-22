//! Recovery of what a cut left in a project, asked for from the hub.

use super::*;
use crate::storage::resource_tools::{Batch, Step as Write, apply};
use crate::studio::welcome::Interrupted;

#[test]
fn cut_changes_of_files_are_recovered_when_accepted_and_nothing_is_open() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = game(&scratch, "Quest")?;
    fs::write(dir.join("top.txt"), "before")?;
    let loose = dir.join("x.fwdoc");
    fs::write(&loose, document(3)?)?;
    let batch = Batch {
        files: vec![builder::Replace {
            path: "top.txt".into(),
            before: b"before".to_vec(),
            after: b"after".to_vec(),
        }],
        moves: Vec::new(),
        pairs: Vec::new(),
    };
    apply(&scratch.file("state"), &dir, &batch, |step| match step {
        Write::Cleanup => Err(std::io::Error::other("stopped")),
        _ => Ok(()),
    })?;
    let mut editor = at_home(scratch)?;
    ask(&mut editor, &dir);
    assert!(matches!(
        decided(&editor),
        Some(Decision::Recover {
            left: Interrupted::Files,
            ..
        })
    ));
    assert_eq!(editor.studio.project_path(), None);

    let loaded =
        crate::storage::load(&crate::storage::Disk, &loose).map_err(|_| Failure("unreadable"))?;
    let opened = editor.studio.integrate(&loaded, None);
    drop(opened.map_err(Failure)?);
    hub(&mut editor, Msg::Home);
    ask(&mut editor, &dir);
    hub(&mut editor, Msg::Recover);
    assert_eq!(
        editor.studio.status,
        "Close the documents of this project before recovering it"
    );
    assert!(!editor.studio.hub.busy());

    hub(&mut editor, Msg::Resume);
    editor.command(F::Close);
    hub(&mut editor, Msg::Home);
    ask(&mut editor, &dir);
    hub(&mut editor, Msg::Recover);
    assert!(editor.studio.hub.busy());
    editor.settle();
    assert_eq!(editor.studio.hub.recovery_failure(), None);
    // Recovering allows nothing: the decision is asked for after it.
    allow(&mut editor);
    assert!(open_in(&editor, &dir));
    Ok(())
}

#[test]
fn interrupted_saves_stop_a_request_until_they_are_finished() -> Outcome {
    let scratch = Scratch::new()?;
    let dir = bare_game(&scratch, "Quest")?;
    let (before, after) = (document(3)?, document(4)?);
    let player = scratch.file("Player.fwdoc");
    fs::write(&player, &before)?;
    let staged = scratch.file(".Player.fwdoc.7.tmp");
    fs::write(&staged, &after)?;
    let journals = scratch.file("journals");
    fs::create_dir_all(&journals)?;
    crate::storage::tests::recovery::forge_as(
        None,
        &journals,
        &player,
        &staged,
        before.as_bytes(),
        after.as_bytes(),
    )?;
    let mut editor = at_home(scratch)?;
    let stopped = |editor: &Editor| {
        matches!(
            decided(editor),
            Some(Decision::Recover {
                left: Interrupted::Saves,
                ..
            })
        )
    };
    ask(&mut editor, &dir);
    assert!(stopped(&editor));
    hub(&mut editor, Msg::Recover);
    editor.settle();
    // Its record asks first, so the request is still stopped.
    assert!(matches!(editor.dialog(), Some(Dialog::Unproven { .. })));
    assert!(stopped(&editor));
    assert!(!editor.studio.hub.busy());
    editor.act(Action::Confirm);
    editor.settle();
    allow(&mut editor);
    assert!(open_in(&editor, &dir));
    assert_eq!(fs::read_to_string(&player)?, after);
    Ok(())
}
