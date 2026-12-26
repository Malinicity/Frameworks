use super::*;
use builder::{Replace, Row};
use std::sync::atomic::AtomicBool;

mod aside;
mod recovery;

type Made<T> = Result<T, Box<dyn std::error::Error>>;

const THING: &str = "[gd_resource type=\"Resource\" format=3]\n";

fn place(name: &str) -> (PathBuf, PathBuf) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(name);
    (root.join("game"), root.join("state"))
}

fn project(name: &str) -> Made<(PathBuf, PathBuf)> {
    let (game, state) = place(name);
    let root = game.parent().ok_or("no folder")?;
    match fs::remove_dir_all(root) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    fs::create_dir_all(game.join("kept"))?;
    fs::create_dir_all(&state)?;
    fs::write(game.join("top.txt"), "before")?;
    fs::write(game.join("thing.tres"), THING)?;
    fs::write(game.join("thing.tres.uid"), "uid://abc\n")?;
    Ok((game, state))
}

fn made(game: &Path) -> Made<Batch> {
    let pairs = vec![(
        String::from("res://thing.tres"),
        String::from("res://kept/thing.tres"),
    )];
    let moves = builder::expand(game, &pairs, &AtomicBool::new(false))?;
    let files = vec![Replace {
        path: "top.txt".into(),
        before: b"before".to_vec(),
        after: b"after".to_vec(),
    }];
    Ok(Batch {
        files,
        moves,
        pairs,
    })
}

fn files(game: &Path) -> Vec<String> {
    let have = |name: &str| if game.join(name).exists() { "1" } else { "0" };
    let top = fs::read_to_string(game.join("top.txt"))
        .map_or_else(|_| String::new(), |held| held.clone());
    vec![
        top,
        have("thing.tres").into(),
        have("thing.tres.uid").into(),
        have("kept/thing.tres").into(),
        have("kept/thing.tres.uid").into(),
    ]
}

/// The records that are published and not settled.
fn records(state: &Path) -> Made<usize> {
    let mut found = 0;
    for entry in fs::read_dir(state.join(FOLDER))? {
        found += usize::from(entry?.file_name().to_string_lossy().ends_with(".batch"));
    }
    Ok(found)
}

/// What a process that ended after `rows` rows leaves.
fn cut(state: &Path, game: &Path, batch: &Batch, rows: usize) -> Made<PathBuf> {
    let guard = Guard::take(state, game).map_err(StoreError::message)?;
    let intent = guard.prepare(batch)?;
    let dir = guard.publish(&intent)?;
    for index in 0..rows {
        rows::forward(game, &intent, index).map_err(|failed| failed.why)?;
    }
    Ok(dir)
}

#[test]
fn a_batch_is_done_whole_and_undone_whole() -> Made<()> {
    let (game, state) = project("editor-unit-intent-whole")?;
    let batch = made(&game)?;
    apply(&state, &game, &batch, |_| Ok(()))?;
    assert_eq!(files(&game), ["after", "0", "0", "1", "1"]);
    assert_eq!(records(&state)?, 0);
    apply(&state, &game, &batch.inverse(), |_| Ok(()))?;
    assert_eq!(files(&game), ["before", "1", "1", "0", "0"]);
    Ok(())
}

#[test]
fn an_interruption_after_any_row_leaves_the_files_as_they_were() -> Made<()> {
    for stop in [
        Step::Before(0),
        Step::After(0),
        Step::Before(1),
        Step::After(1),
        Step::Before(2),
        Step::After(2),
        Step::Commit,
    ] {
        let (game, state) = project("editor-unit-intent-interrupted")?;
        let batch = made(&game)?;
        let said = apply(&state, &game, &batch, |step| {
            if step == stop {
                Err(io::Error::other("interrupted"))
            } else {
                Ok(())
            }
        });
        let said = said.err().ok_or("it finished")?;
        assert!(said.contains("reversed"), "{stop:?} {said}");
        assert_eq!(files(&game), ["before", "1", "1", "0", "0"], "{stop:?}");
        assert_eq!(records(&state)?, 0);
    }
    Ok(())
}

#[test]
fn a_batch_that_was_cut_is_put_back_when_the_project_is_admitted() -> Made<()> {
    let (game, state) = project("editor-unit-intent-recover")?;
    let batch = made(&game)?;
    // The first two rows were done, and the process ended.
    let dir = cut(&state, &game, &batch, 2)?;
    assert_eq!(files(&game)[0], "after");
    assert_eq!(recover_project(&state, &game), Ok(Recovery::Reversed));
    assert_eq!(files(&game), ["before", "1", "1", "0", "0"]);
    assert!(!dir.exists());
    // Twice is the same as once.
    assert_eq!(recover_project(&state, &game), Ok(Recovery::Clean));
    // A batch that finished is only dropped.
    let (game, state) = project("editor-unit-intent-committed")?;
    let batch = made(&game)?;
    let dir = cut(&state, &game, &batch, 3)?;
    record::commit(&dir)?;
    assert_eq!(recover_project(&state, &game), Ok(Recovery::Finished));
    assert_eq!(files(&game), ["after", "0", "0", "1", "1"]);
    Ok(())
}

#[test]
fn what_someone_else_changed_is_kept_and_said() -> Made<()> {
    let (game, state) = project("editor-unit-intent-conflict")?;
    let batch = made(&game)?;
    let said = apply(&state, &game, &batch, |step| {
        if step == Step::After(0) {
            fs::write(game.join("top.txt"), "the author's own edit")?;
            return Err(io::Error::other("interrupted"));
        }
        Ok(())
    });
    let said = said.err().ok_or("it finished")?;
    assert!(said.contains(RECOVERY), "{said}");
    assert_eq!(
        fs::read_to_string(game.join("top.txt"))?,
        "the author's own edit"
    );
    // Nothing else is applied, run or exported while the first is unsettled.
    let refused = apply(&state, &game, &batch, |_| Ok(()))
        .err()
        .ok_or("it went on")?;
    assert!(refused.contains(RECOVERY), "{refused}");
    assert!(settled(&state, &game).is_err());
    Ok(())
}

#[test]
fn a_file_that_changed_since_the_tool_looked_is_not_replaced() -> Made<()> {
    let (game, state) = project("editor-unit-intent-stale")?;
    let batch = made(&game)?;
    fs::write(game.join("top.txt"), "edited meanwhile")?;
    let said = apply(&state, &game, &batch, |_| Ok(()))
        .err()
        .ok_or("it applied")?;
    assert!(said.contains("changed since"), "{said}");
    assert_eq!(
        fs::read_to_string(game.join("top.txt"))?,
        "edited meanwhile"
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_read_only_file_is_not_removed() -> Made<()> {
    let (game, _state) = project("resource-tools-read-only")?;
    let kept = game.join("top.txt");
    let mut permissions = fs::metadata(&kept)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&kept, permissions.clone())?;
    let removed = rows::removed(&kept, b"before");
    let there = kept.is_file();
    if there {
        #[expect(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&kept, permissions)?;
    }
    assert!(there, "a read-only file was removed");
    assert!(removed.is_err());
    Ok(())
}

#[test]
fn a_destination_that_appears_with_the_same_bytes_is_not_taken_for_ours() -> Made<()> {
    for text in [THING, "another"] {
        let (game, state) = project("editor-unit-intent-foreign")?;
        let batch = made(&game)?;
        let theirs = game.join("kept/thing.tres");
        let said = apply(&state, &game, &batch, |step| {
            if step == Step::Before(1) {
                fs::write(&theirs, text)?;
            }
            Ok(())
        });
        said.err().ok_or("it finished")?;
        assert_eq!(fs::read_to_string(&theirs)?, text);
        assert_eq!(files(&game), ["before", "1", "1", "1", "0"], "{text}");
    }
    Ok(())
}

#[test]
fn a_cut_between_the_two_names_of_one_file_removes_only_the_new_one() -> Made<()> {
    let (game, state) = project("editor-unit-intent-two-names")?;
    let batch = made(&game)?;
    cut(&state, &game, &batch, 1)?;
    fs::hard_link(game.join("thing.tres"), game.join("kept/thing.tres"))?;
    assert_eq!(recover_project(&state, &game), Ok(Recovery::Reversed));
    assert_eq!(files(&game), ["before", "1", "1", "0", "0"]);
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_file_that_cannot_be_read_is_kept_under_both_names() -> Made<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let (game, state) = project("editor-unit-intent-locked")?;
    let batch = made(&game)?;
    cut(&state, &game, &batch, 1)?;
    fs::write(game.join("kept/thing.tres"), THING)?;
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(game.join("kept/thing.tres"))?;
    let found = recover_project(&state, &game).map_err(StoreError::message)?;
    drop(held);
    assert!(matches!(found, Recovery::Conflict(_)), "{found:?}");
    assert_eq!(files(&game)[1], "1");
    assert_eq!(files(&game)[3], "1");
    Ok(())
}

fn spaced(game: &Path) -> Made<Batch> {
    fs::create_dir_all(game.join("art"))?;
    fs::create_dir_all(game.join("new"))?;
    fs::write(game.join("art/Héroe Idle 2.png"), "pixels")?;
    fs::write(game.join("art/Héroe Idle 2.png.uid"), "uid://png\n")?;
    let pairs = vec![(
        String::from("res://art/Héroe Idle 2.png"),
        String::from("res://new/Héroe Idle 2.png"),
    )];
    Ok(Batch {
        files: Vec::new(),
        moves: builder::expand(game, &pairs, &AtomicBool::new(false))?,
        pairs,
    })
}

#[test]
fn names_with_spaces_survive_a_cut_and_a_restart() -> Made<()> {
    let (game, state) = project("editor-unit-intent-spaces")?;
    let batch = spaced(&game)?;
    cut(&state, &game, &batch, 1)?;
    assert_eq!(recover_project(&state, &game), Ok(Recovery::Reversed));
    assert!(game.join("art/Héroe Idle 2.png").is_file());
    assert!(game.join("art/Héroe Idle 2.png.uid").is_file());
    assert!(!game.join("new/Héroe Idle 2.png").exists());
    assert!(!game.join("new/Héroe Idle 2.png.uid").exists());
    Ok(())
}

#[test]
fn a_new_batch_never_adds_edits_moves_or_deletes_a_manifest() -> Made<()> {
    let (game, state) = project("editor-unit-intent-manifest")?;
    fs::write(game.join("Game.fwks"), "before")?;
    fs::write(game.join("kept/.FWKS"), "before")?;
    let edit = |path: &str| Replace {
        path: path.into(),
        before: b"before".to_vec(),
        after: b"after".to_vec(),
    };
    let row = |from: &str, to: &str| Row {
        from: from.into(),
        to: to.into(),
        size: 6,
        sum: Base::of(b"before").hash,
    };
    let edited = [edit("Game.fwks"), edit("kept/.FWKS")].map(|held| (vec![held], vec![]));
    // Moving one away deletes it, and moving a file onto the suffix adds one.
    let moved = [
        row("Game.fwks", "kept/game.txt"),
        row("top.txt", "other.FwKs"),
    ]
    .map(|row| (vec![], vec![row]));
    let batch = |(files, moves)| Batch {
        files,
        moves,
        pairs: Vec::new(),
    };
    // The plan refuses a move on its own, so the last word is asked directly.
    let guard = Guard::take(&state, &game).map_err(StoreError::message)?;
    for held in edited.clone().into_iter().chain(moved) {
        let refused = guard.prepare(&batch(held)).err().ok_or("admitted")?;
        assert!(refused.to_string().contains("manifest"), "{refused}");
    }
    drop(guard);
    for held in edited {
        let said = apply(&state, &game, &batch(held), |_| Ok(()));
        let said = said.err().ok_or("it was done")?;
        assert!(said.contains("manifest"), "{said}");
        assert_eq!(records(&state)?, 0);
    }
    assert_eq!(fs::read_to_string(game.join("Game.fwks"))?, "before");
    Ok(())
}

#[test]
fn a_record_is_found_without_taking_the_writer_or_creating_anything() -> Made<()> {
    let (game, state) = project("editor-unit-intent-recorded")?;
    assert_eq!(recorded(&state, &game), Ok(false));
    assert!(!state.join(FOLDER).exists());
    let batch = made(&game)?;
    cut(&state, &game, &batch, 2)?;
    assert_eq!(recorded(&state, &game), Ok(true));
    // Asking changed nothing: the files and the record are as they were left.
    assert_eq!(files(&game)[0], "after");
    assert_eq!(records(&state)?, 1);
    // Another writer holding the project does not hide the record.
    let guard = Guard::take(&state, &game).map_err(StoreError::message)?;
    assert_eq!(recorded(&state, &game), Ok(true));
    drop(guard);
    assert_eq!(recover_project(&state, &game), Ok(Recovery::Reversed));
    assert_eq!(recorded(&state, &game), Ok(false));
    assert!(recorded(&state, &game.join("absent")).is_err());
    Ok(())
}

#[test]
fn a_move_that_rewrites_what_names_it_is_done_whole_and_undone_whole() -> Made<()> {
    const BEFORE: &str = "[gd_scene format=3]\n[ext_resource path=\"res://thing.tres\" id=\"1\"]\n";
    const AFTER: &str =
        "[gd_scene format=3]\n[ext_resource path=\"res://kept/thing.tres\" id=\"1\"]\n";
    const MOVED: &str = "[gd_resource type=\"Resource\" format=3]\n\n[resource]\n";
    let (game, state) = project("editor-unit-intent-rewrite")?;
    fs::write(game.join("level.tscn"), BEFORE)?;
    // The import record beside a moved file is written and moved with it.
    const RECORD: &str = "[deps]\n\nsource_file=\"res://thing.tres\"\n";
    const KEPT: &str = "[deps]\n\nsource_file=\"res://kept/thing.tres\"\n";
    fs::write(game.join("thing.tres.import"), RECORD)?;
    let pairs = vec![(
        String::from("res://thing.tres"),
        String::from("res://kept/thing.tres"),
    )];
    let replace = |path: &str, before: &str, after: &str| Replace {
        path: path.into(),
        before: before.into(),
        after: after.into(),
    };
    let files = vec![
        replace("level.tscn", BEFORE, AFTER),
        replace("thing.tres", THING, MOVED),
        replace("thing.tres.import", RECORD, KEPT),
    ];
    let rewritten = ["level.tscn", "thing.tres", "thing.tres.import"].map(String::from);
    let cancel = AtomicBool::new(false);
    let moves = builder::Row::planned(&game, &pairs, &rewritten, &cancel)?;
    let batch = Batch {
        files,
        moves,
        pairs,
    };
    apply(&state, &game, &batch, |_| Ok(()))?;
    assert_eq!(fs::read_to_string(game.join("level.tscn"))?, AFTER);
    assert_eq!(fs::read_to_string(game.join("kept/thing.tres"))?, MOVED);
    let record = game.join("kept/thing.tres.import");
    assert_eq!(fs::read_to_string(&record)?, KEPT);
    apply(&state, &game, &batch.inverse(), |_| Ok(()))?;
    assert_eq!(fs::read_to_string(game.join("level.tscn"))?, BEFORE);
    assert_eq!(fs::read_to_string(game.join("thing.tres"))?, THING);
    assert_eq!(fs::read_to_string(game.join("thing.tres.import"))?, RECORD);
    assert!(!game.join("kept/thing.tres").exists() && !record.exists());
    Ok(())
}
