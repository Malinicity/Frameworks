//! A folder that cannot be recognised leaves the project whole, as it was shown, or not at all.

use super::*;

const TOOLS: &str = "frameworks_tools";

/// A folder of tools without the mark of its owner, with a note of the author in a folder of its
/// own.
fn unmarked(name: &str) -> Made<(PathBuf, PathBuf, Aside)> {
    let (game, state) = project(name)?;
    fs::create_dir_all(game.join(TOOLS).join("kept/empty"))?;
    fs::write(game.join(TOOLS).join("first.txt"), "first")?;
    fs::write(game.join(TOOLS).join("kept/note.txt"), "mine")?;
    let found = builder::find(&game)?;
    let (mut shown, refused) = unrecognised(&game, &found);
    assert_eq!(refused, Vec::<String>::new());
    let shown = shown.pop().ok_or("nothing is offered to be set aside")?;
    Ok((game, state, shown))
}

#[test]
fn a_folder_is_set_aside_only_as_it_was_shown() -> Made<()> {
    let (game, state, shown) = unmarked("editor-unit-aside")?;
    let listed: Vec<&str> = shown.files.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(
        listed,
        [
            "frameworks_tools/first.txt",
            "frameworks_tools/kept/note.txt"
        ]
    );
    let backup = state.with_file_name("aside-backup");
    fs::write(game.join(TOOLS).join("late.txt"), "added after")?;
    let said = set_aside(&state, &game, &backup, &shown)
        .err()
        .ok_or("it moved what was not shown")?;
    assert!(said.contains("since it was shown"), "{said}");
    assert!(game.join(TOOLS).join("kept/note.txt").is_file() && !backup.exists());
    fs::remove_file(game.join(TOOLS).join("late.txt"))?;
    set_aside(&state, &game, &backup, &shown)?;
    assert!(!game.join(TOOLS).exists());
    let copy = backup.join(TOOLS);
    assert_eq!(fs::read_to_string(copy.join("kept/note.txt"))?, "mine");
    assert!(copy.join("kept/empty").is_dir());
    assert!(builder::find(&game)?.is_empty());
    assert_eq!(records(&state)?, 0);
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_folder_that_cannot_leave_whole_stays_whole() -> Made<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let (game, state, shown) = unmarked("editor-unit-aside-held")?;
    // Readers are admitted and nothing else, so the second file cannot be removed.
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(game.join(TOOLS).join("kept/note.txt"))?;
    let backup = state.with_file_name("aside-held-backup");
    let said = set_aside(&state, &game, &backup, &shown)
        .err()
        .ok_or("a held file left")?;
    drop(held);
    assert!(said.contains("reversed"), "{said}");
    assert_eq!(
        fs::read_to_string(game.join(TOOLS).join("first.txt"))?,
        "first"
    );
    assert!(game.join(TOOLS).join("kept/empty").is_dir());
    assert_eq!(records(&state)?, 0);
    Ok(())
}
