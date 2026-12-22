use super::*;
use std::sync::atomic::AtomicBool;

type Made<T> = Result<T, Box<dyn std::error::Error>>;

fn project(name: &str) -> Made<(PathBuf, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let game = root.join("game");
    fs::create_dir_all(game.join("kept"))?;
    fs::create_dir_all(root.join("state"))?;
    fs::write(game.join("top.tscn"), "before")?;
    fs::write(game.join("thing.tres"), "thing")?;
    fs::write(game.join("thing.tres.uid"), "uid://abc\n")?;
    Ok((game, root.join("state")))
}

fn made(game: &Path) -> Made<Batch> {
    let pairs = vec![(
        String::from("res://thing.tres"),
        String::from("res://kept/thing.tres"),
    )];
    let moves = builder::expand(game, &pairs, &AtomicBool::new(false))?;
    let files = vec![Replace {
        path: "top.tscn".into(),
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
    let top = fs::read_to_string(game.join("top.tscn"))
        .map_or_else(|_| String::new(), |held| held.clone());
    vec![
        top,
        have("thing.tres").into(),
        have("thing.tres.uid").into(),
        have("kept/thing.tres").into(),
        have("kept/thing.tres.uid").into(),
    ]
}

#[test]
fn a_batch_is_done_whole_and_undone_whole() -> Made<()> {
    let (game, state) = project("editor-unit-intent-whole")?;
    let batch = made(&game)?;
    apply(&state, &game, &batch, |_| Ok(()))?;
    assert_eq!(files(&game), ["after", "0", "0", "1", "1"]);
    assert!(!state.join(FOLDER).join("batch").exists());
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
        assert!(!state.join(FOLDER).join("batch").exists());
    }
    Ok(())
}

#[test]
fn a_batch_that_was_cut_is_put_back_when_the_application_starts_again() -> Made<()> {
    let (game, state) = project("editor-unit-intent-recover")?;
    let batch = made(&game)?;
    let dir = record(&state, &game, &batch)?;
    // The first two rows were done, and the process ended.
    let held = batch.files.first().ok_or("no file")?;
    replaced(&game.join(&held.path), &held.before, &held.after)?;
    let first = batch.moves.first().ok_or("no move")?;
    renamed(&game, first)?;
    assert_eq!(files(&game), ["after", "0", "1", "1", "0"]);
    assert_eq!(recover(&state), None);
    assert_eq!(files(&game), ["before", "1", "1", "0", "0"]);
    assert!(!dir.exists());
    // Twice is the same as once.
    assert_eq!(recover(&state), None);
    // A batch that finished is only dropped.
    let (game, state) = project("editor-unit-intent-committed")?;
    let batch = made(&game)?;
    let dir = record(&state, &game, &batch)?;
    for held in &batch.files {
        replaced(&game.join(&held.path), &held.before, &held.after)?;
    }
    fs::remove_file(dir.join(STATE))?;
    written(&dir.join(STATE), COMMITTED.as_bytes())?;
    assert_eq!(recover(&state), None);
    assert_eq!(files(&game)[0], "after");
    Ok(())
}

#[test]
fn what_someone_else_changed_is_kept_and_said() -> Made<()> {
    let (game, state) = project("editor-unit-intent-conflict")?;
    let batch = made(&game)?;
    let said = apply(&state, &game, &batch, |step| {
        if step == Step::After(0) {
            fs::write(game.join("top.tscn"), "the author's own edit")?;
            return Err(io::Error::other("interrupted"));
        }
        Ok(())
    });
    let said = said.err().ok_or("it finished")?;
    assert!(said.contains(RECOVERY), "{said}");
    assert_eq!(
        fs::read_to_string(game.join("top.tscn"))?,
        "the author's own edit"
    );
    // Nothing else is applied while the first is unsettled.
    let refused = apply(&state, &game, &batch, |_| Ok(()))
        .err()
        .ok_or("it went on")?;
    assert!(refused.contains(RECOVERY), "{refused}");
    Ok(())
}

#[test]
fn a_file_that_changed_since_the_tool_looked_is_not_replaced() -> Made<()> {
    let (game, state) = project("editor-unit-intent-stale")?;
    let batch = made(&game)?;
    fs::write(game.join("top.tscn"), "edited meanwhile")?;
    let said = apply(&state, &game, &batch, |_| Ok(()))
        .err()
        .ok_or("it applied")?;
    assert!(said.contains("changed since"), "{said}");
    assert_eq!(
        fs::read_to_string(game.join("top.tscn"))?,
        "edited meanwhile"
    );
    Ok(())
}
