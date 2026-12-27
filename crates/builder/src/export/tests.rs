use super::place::{Staged, publish, recover};
use super::{ExportError, check};
use std::cell::Cell;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

mod authoring;
mod declared;
mod lock;
mod product;

type Outcome = Result<(), Box<dyn std::error::Error>>;

const EXE: &str = "game.x86_64";
const PCK: &str = "game.pck";

fn folder(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/export-place");
    let root = root.join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    fs::create_dir_all(&root)?;
    Ok(root)
}

/// Publish `files`, each a name and what it holds, in `target`.
fn exported(
    target: &Path,
    replace: bool,
    files: &[(&str, &str)],
    step: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<(), ExportError> {
    exported_as((target, EXE), replace, files, step)
}

fn exported_as(
    (target, output): (&Path, &str),
    replace: bool,
    files: &[(&str, &str)],
    step: &dyn Fn(&Path) -> std::io::Result<()>,
) -> Result<(), ExportError> {
    let mut stage = Staged::beside(target)?;
    let mut names = Vec::new();
    for (name, text) in files {
        let path = stage.path.join(name);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, text)?;
        names.push(PathBuf::from(name));
    }
    let to = (OsStr::new(output), replace);
    publish(&mut stage, target, to, &names, &|_| Ok(()), step)
}

fn plain(_: &Path) -> std::io::Result<()> {
    Ok(())
}

fn read(target: &Path, name: &str) -> Option<String> {
    fs::read_to_string(target.join(name)).ok()
}

/// Every name in `target`, sorted.
fn names(target: &Path) -> Result<Vec<String>, std::io::Error> {
    let mut held = Vec::new();
    for entry in fs::read_dir(target)? {
        held.push(entry?.file_name().to_string_lossy().into_owned());
    }
    held.sort();
    Ok(held)
}

#[test]
fn only_what_an_earlier_export_wrote_is_replaced() -> Outcome {
    let target = folder("owned")?;
    let first = [
        (EXE, "one"),
        (PCK, "data"),
        ("libframeworks_game_1.so", "library"),
    ];
    exported(&target, false, &first, &plain)?;
    fs::write(target.join("notes.txt"), "mine")?;
    let second = [
        (EXE, "two"),
        (PCK, "more"),
        ("libframeworks_game_2.so", "next"),
    ];
    assert!(matches!(
        exported(&target, false, &second, &plain),
        Err(ExportError::Present(_))
    ));
    exported(&target, true, &second, &plain)?;
    // The library of before went with the files it was made with.
    let record = "game.x86_64.frameworks-export";
    let held = [PCK, EXE, record, "libframeworks_game_2.so", "notes.txt"];
    assert_eq!(names(&target)?, held);
    assert_eq!(read(&target, "notes.txt").as_deref(), Some("mine"));
    // What someone changed since is not replaced, and nothing else is either.
    fs::write(target.join(PCK), "edited")?;
    // The editor hands canonical paths.
    let canonical = fs::canonicalize(&target)?;
    let refused = exported(&canonical, true, &first, &plain);
    let Err(ExportError::Refused(_)) = refused else {
        return Err("a changed file was replaced".into());
    };
    assert_eq!(read(&target, EXE).as_deref(), Some("two"));
    assert_eq!(read(&target, PCK).as_deref(), Some("edited"));
    assert_eq!(names(&target)?, held);
    Ok(())
}

#[test]
fn what_no_export_wrote_is_never_replaced() -> Outcome {
    let files = [(EXE, "game"), (PCK, "data")];
    for (at, present) in [PCK, EXE].into_iter().enumerate() {
        let target = folder(&["foreign-", &at.to_string()].concat())?;
        fs::write(target.join(present), "mine")?;
        let refused = exported(&target, true, &files, &plain);
        assert!(matches!(refused, Err(ExportError::Refused(_))), "{present}");
        assert_eq!(names(&target)?, [present]);
    }
    // A name that differs in case is another file, and stays as it is.
    let target = folder("other-case")?;
    fs::write(target.join("GAME.X86_64"), "mine")?;
    exported(&target, true, &files, &plain)?;
    assert_eq!(read(&target, "GAME.X86_64").as_deref(), Some("mine"));
    assert_eq!(read(&target, EXE).as_deref(), Some("game"));
    let target = folder("directory")?;
    fs::create_dir(target.join(PCK))?;
    assert!(exported(&target, true, &files, &plain).is_err());
    assert_eq!(names(&target)?, [PCK]);
    // Another game of Frameworks shares no folder with this one.
    let target = folder("shared")?;
    fs::write(target.join("libframeworks_game_9.so"), "other")?;
    assert!(exported(&target, true, &files, &plain).is_err());
    assert_eq!(names(&target)?, ["libframeworks_game_9.so"]);
    Ok(())
}

#[test]
fn a_publication_that_fails_part_way_puts_every_file_back() -> Outcome {
    let first = [(EXE, "one"), (PCK, "data")];
    let second = [(EXE, "two"), (PCK, "more"), ("new.so", "new")];
    // After the first file set aside, after the first published, and late.
    for failing in [1, 2, 5] {
        let target = folder(&["rollback-", &failing.to_string()].concat())?;
        exported(&target, false, &first, &plain)?;
        let before = names(&target)?;
        let steps = Cell::new(0);
        let refused = exported(&target, true, &second, &|_| {
            steps.set(steps.get() + 1);
            if steps.get() == failing {
                return Err(std::io::Error::other("stopped here"));
            }
            Ok(())
        });
        assert!(refused.is_err(), "{failing}");
        assert_eq!(names(&target)?, before, "{failing}");
        assert_eq!(read(&target, EXE).as_deref(), Some("one"));
        assert_eq!(read(&target, PCK).as_deref(), Some("data"));
    }
    Ok(())
}

#[test]
fn a_refusal_with_every_file_in_place_puts_back_what_was_there() -> Outcome {
    let target = folder("superseded")?;
    exported(&target, false, &[(EXE, "one")], &plain)?;
    let before = names(&target)?;
    for late in [false, true] {
        let mut stage = Staged::beside(&target)?;
        fs::write(stage.path.join(EXE), "two")?;
        let still = |placed: bool| match placed == late {
            true => Err(ExportError::Refused("the project changed".into())),
            false => Ok(()),
        };
        let to = (OsStr::new(EXE), true);
        let files = [PathBuf::from(EXE)];
        let refused = publish(&mut stage, &target, to, &files, &still, &plain);
        drop(stage);
        assert!(refused.is_err(), "{late}");
        assert_eq!(names(&target)?, before, "{late}");
        assert_eq!(read(&target, EXE).as_deref(), Some("one"));
    }
    Ok(())
}

#[test]
fn what_cannot_be_put_back_stays_where_it_was_kept() -> Outcome {
    use std::os::unix::fs::PermissionsExt;
    let target = folder("denied")?;
    exported(&target, false, &[(EXE, "one")], &plain)?;
    let mode = |held: u32| fs::set_permissions(&target, fs::Permissions::from_mode(held));
    let refused = exported(&target, true, &[(EXE, "two")], &|path| {
        // The folder stops taking changes once the new program is in it,
        // then something fails. Root is not held by this; no test runs as it.
        if fs::read_to_string(path).is_ok_and(|text| text == "two") {
            mode(0o555)?;
            return Err(std::io::Error::other("stopped here"));
        }
        Ok(())
    });
    mode(0o755)?;
    let Err(ExportError::Refused(why)) = refused else {
        return Err("it was not told".into());
    };
    assert!(why.contains("not removed"), "{why}");
    let kept = why
        .split("kept in ")
        .nth(1)
        .and_then(|rest| rest.lines().next());
    let kept = kept.ok_or("no folder is named")?;
    let backup = Path::new(kept).join(".previous").join(EXE);
    assert_eq!(fs::read_to_string(backup)?, "one");
    Ok(())
}

#[test]
fn a_game_holds_the_library_it_was_built_with_and_nothing_of_the_editor() -> Outcome {
    let target = folder("set")?;
    for name in [
        "plugin.so",
        "libframeworks_game_1.so",
        "libframeworks_tools_1.so",
    ] {
        fs::write(target.join(name), "bytes")?;
    }
    let files = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
    // A library of another plugin is its own affair.
    check(&target, &files(&["plugin.so"]), None, &[])?;
    assert!(check(&target, &files(&["libframeworks_game_1.so"]), None, &[]).is_err());
    assert!(check(&target, &files(&["libframeworks_tools_1.so"]), None, &[]).is_err());
    Ok(())
}

const BEFORE: [(&str, &str); 2] = [(EXE, "one"), (PCK, "data")];
const AFTER: [(&str, &str); 3] = [(EXE, "two"), (PCK, "data"), ("more/notes.txt", "new")];

/// What tells a run of these tests to be the export that is killed.
const KILLED: &str = "FRAMEWORKS_KILLED_EXPORT";

/// The process `interrupted` starts. Run with no order, it does nothing.
#[test]
fn an_export_that_is_to_be_killed() -> Outcome {
    let Ok(order) = std::env::var(KILLED) else {
        return Ok(());
    };
    let (moves, target) = order.split_once(' ').ok_or("no order")?;
    let moves: usize = moves.parse()?;
    let done = Cell::new(0);
    exported(Path::new(target), true, &AFTER, &|_| {
        done.set(done.get() + 1);
        if done.get() == moves {
            std::process::abort();
        }
        Ok(())
    })?;
    Ok(())
}

/// An export whose process dies after `moves` moves: nothing of it runs
/// again. `false` when it ended before there were that many.
fn interrupted(target: &Path, moves: usize) -> Result<bool, Box<dyn std::error::Error>> {
    let order = [&moves.to_string(), " ", target.to_str().ok_or("no name")?].concat();
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command.args(["--exact", "export::tests::an_export_that_is_to_be_killed"]);
    let ran = command.env(KILLED, order).output()?;
    // A test that failed ends with 101: that is no kill.
    if ran.status.code() == Some(101) {
        return Err(String::from_utf8_lossy(&ran.stdout).into_owned().into());
    }
    Ok(!ran.status.success())
}

/// What `target` holds: every name and, for a file, its text.
fn held(target: &Path) -> Result<Vec<(String, Option<String>)>, std::io::Error> {
    let found = names(target)?;
    Ok(found
        .into_iter()
        .map(|name| {
            let text = read(target, &name);
            (name, text)
        })
        .collect())
}

#[test]
fn an_export_cut_off_at_any_move_is_put_back_by_the_next() -> Outcome {
    let mut moves = 1;
    loop {
        let target = folder("interrupted")?;
        exported(&target, false, &BEFORE, &plain)?;
        let before = held(&target)?;
        if !interrupted(&target, moves)? {
            break;
        }
        recover(&target)?;
        assert_eq!(held(&target)?, before, "cut after move {moves}");
        exported(&target, true, &AFTER, &plain)?;
        assert_eq!(read(&target, EXE).as_deref(), Some("two"));
        moves += 1;
    }
    assert!(moves > 5, "only {moves} moves were cut");
    Ok(())
}

#[test]
fn an_export_that_is_still_running_is_left_alone() -> Outcome {
    let target = folder("running")?;
    exported(&target, false, &BEFORE, &plain)?;
    let asked = Cell::new(0);
    exported(&target, true, &AFTER, &|_| {
        asked.set(asked.get() + 1);
        recover(&target).map_err(|error| std::io::Error::other(error.to_string()))
    })?;
    assert!(asked.get() > 0);
    assert_eq!(read(&target, EXE).as_deref(), Some("two"));
    Ok(())
}

#[test]
fn a_publication_that_fails_leaves_no_folder_it_made() -> Outcome {
    let target = folder("folders")?;
    exported(&target, false, &BEFORE, &plain)?;
    let before = held(&target)?;
    let failed = exported(
        &target,
        true,
        &AFTER,
        &|path| match path.ends_with("notes.txt") {
            true => Err(std::io::Error::other("stopped here")),
            false => Ok(()),
        },
    );
    assert!(failed.is_err());
    assert_eq!(held(&target)?, before);
    // Nor the folder of a game that was never there.
    let fresh = target.join("deeper").join("game");
    let failed = exported(&fresh, false, &BEFORE, &|_| {
        Err(std::io::Error::other("stopped here"))
    });
    assert!(failed.is_err());
    assert_eq!(held(&target)?, before);
    Ok(())
}

#[test]
fn what_another_put_in_the_place_of_a_cut_off_export_is_told() -> Outcome {
    let target = folder("taken")?;
    exported(&target, false, &BEFORE, &plain)?;
    // The program of before is aside and nothing is in its place yet.
    assert!(interrupted(&target, 1)?);
    fs::write(target.join(EXE), "mine")?;
    let Err(ExportError::Refused(why)) = recover(&target) else {
        return Err("it was not told".into());
    };
    assert_eq!(read(&target, EXE).as_deref(), Some("mine"));
    let kept = why
        .split("kept in ")
        .nth(1)
        .and_then(|rest| rest.split(". Take").next());
    let kept = kept.ok_or("no folder is named")?;
    let backup = Path::new(kept).join(".previous").join(EXE);
    assert_eq!(fs::read_to_string(backup)?, "one");
    Ok(())
}

/// What another wrote in the place of `name`, the same as the export holds.
fn taken_over(target: &Path, name: &str, text: &str) -> std::io::Result<()> {
    let path = target.join(name);
    match fs::remove_file(&path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        Ok(()) | Err(_) => {}
    }
    fs::write(path, text)
}

#[test]
fn a_file_another_wrote_the_same_is_not_taken_for_one_of_the_export() -> Outcome {
    // Written before the export reached it, and in the place of what it put.
    for name in [PCK, EXE] {
        let target = folder("same-text")?;
        assert!(interrupted(&target, 1)?);
        let text = if name == EXE { "two" } else { "data" };
        taken_over(&target, name, text)?;
        recover(&target)?;
        assert_eq!(read(&target, name).as_deref(), Some(text), "{name}");
    }
    // The same while the export runs and then fails.
    let target = folder("same-text")?;
    let failed = exported(&target, false, &BEFORE, &|path| {
        if !path.ends_with(EXE) {
            return Ok(());
        }
        taken_over(&target, EXE, "one")?;
        Err(std::io::Error::other("stopped here"))
    });
    assert!(failed.is_err());
    assert_eq!(read(&target, EXE).as_deref(), Some("one"));
    Ok(())
}

#[test]
fn two_exports_do_not_write_into_one_folder_at_once() -> Outcome {
    let target = folder("two-writers")?;
    let asked = Cell::new(0);
    exported(&target, false, &BEFORE, &|_| {
        asked.set(asked.get() + 1);
        let other = [("tool.x86_64", "tool")];
        match exported_as((&target, "tool.x86_64"), false, &other, &plain) {
            Err(ExportError::Refused(why)) if why.contains("Another export") => Ok(()),
            _ => Err(std::io::Error::other("a second writer got in")),
        }
    })?;
    assert!(asked.get() > 0);
    // Once it ended, the folder is free, and nothing of the hold stays.
    exported_as(
        (&target, "tool.x86_64"),
        false,
        &[("tool.x86_64", "tool")],
        &plain,
    )?;
    assert!(!names(&target)?.iter().any(|name| name.starts_with("lock.")));
    Ok(())
}

#[test]
fn a_stage_that_cannot_be_made_leaves_no_folder_of_its_own() -> Outcome {
    let target = folder("unmade")?;
    let deeper = target.join("new").join("x".repeat(300));
    assert!(Staged::beside(&deeper).is_err());
    assert!(names(&target)?.is_empty());
    Ok(())
}
