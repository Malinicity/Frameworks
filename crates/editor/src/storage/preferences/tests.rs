use super::{Fade, Favorite, Preferences, Unread, load, read, write};
use crate::storage::tests::Scratch;
use crate::storage::{Expect, StoreError, observe};
use crate::theme::Contrast;
use std::error::Error;
use std::path::PathBuf;
use visual::document::GraphId;
use visual::graph::Position;
use visual::semantic::Mark;

type Outcome = Result<(), Box<dyn Error>>;

/// Write over whatever is there.
fn keep(file: &std::path::Path, chosen: &Preferences) -> Result<(), &'static str> {
    let expect = observe(&crate::storage::Disk, file).map_err(StoreError::message)?;
    write(file, chosen, expect)
        .map(drop)
        .map_err(StoreError::message)
}

#[test]
fn everything_the_user_chose_comes_back() -> Outcome {
    let folder = Scratch::named("preferences-round-trip")?;
    let file = folder.file("preferences.txt");
    let chosen = Preferences {
        contrast: Contrast::High,
        jump_to_errors: true,
        reopen_last_project: true,
        fade: Fade::Long,
        engine: Some(PathBuf::from(r"C:\Games\Godot 4.8\godot.exe")),
        project: Some(PathBuf::from(r"D:\Mis proyectos\Ñandú")),
        trusted: vec![PathBuf::from(r"D:\Mis proyectos\Ñandú")],
        favorites: Vec::from([
            Favorite::new("", "Branch"),
            Favorite::new("Node", "Call add child"),
        ]),
        marks: [None, Some(7)]
            .map(|node| {
                let mark = Mark {
                    name: "Muerte del jefe".into(),
                    graph: GraphId::new(2),
                    node,
                    at: Position::new(-40, 900),
                };
                (u128::MAX - 1, mark)
            })
            .into(),
    };
    keep(&file, &chosen)?;
    assert_eq!(read(&file), chosen);
    keep(&file, &Preferences::default())?;
    assert_eq!(read(&file), Preferences::default());
    Ok(())
}

#[test]
fn a_file_written_before_paths_existed_still_reads() -> Outcome {
    let folder = Scratch::named("preferences-legacy")?;
    let file = folder.file("preferences.txt");
    std::fs::write(&file, "frameworks-preferences 1\ncontrast high\n")?;
    let held = read(&file);
    assert_eq!(held.contrast, Contrast::High);
    assert_eq!((held.engine, held.project), (None, None));
    assert!(!held.reopen_last_project);
    Ok(())
}

#[test]
fn a_write_is_over_what_was_read_and_nothing_else() -> Outcome {
    let folder = Scratch::named("preferences-expected")?;
    let dir = folder.path().to_path_buf();
    let file = dir.join("preferences.txt");
    drop(std::fs::remove_file(&file));
    let absent = load(&file).map_err(Unread::message)?;
    assert_eq!(absent, (Preferences::default(), Expect::Absent));

    let first = write(&file, &absent.0, absent.1).map_err(StoreError::message)?;
    let (held, expect) = load(&file).map_err(Unread::message)?;
    assert_eq!(expect, Expect::Matches(first.base));
    assert_eq!(write(&file, &held, Expect::Absent), Err(StoreError::Exists));

    let theirs = "frameworks-preferences 1\ncontrast high\n";
    std::fs::write(&file, theirs)?;
    assert_eq!(write(&file, &held, expect), Err(StoreError::Changed));
    assert_eq!(std::fs::read_to_string(&file)?, theirs);

    std::fs::write(&file, "frameworks-preferences 2\n")?;
    assert_eq!(load(&file), Err(Unread::Version));
    std::fs::write(&file, [0xff, 0xfe])?;
    assert_eq!(load(&file), Err(Unread::Failed(StoreError::NotText)));
    std::fs::write(&file, "x".repeat(256 * 1024 + 1))?;
    assert_eq!(load(&file), Err(Unread::Failed(StoreError::TooLarge)));
    assert_eq!(
        load(&dir).map_err(|unread| matches!(unread, Unread::Failed(_))),
        Err(true)
    );
    Ok(())
}

#[test]
fn a_file_that_is_not_ours_or_a_line_that_is_not_understood_is_not_trusted() -> Outcome {
    let dir = Scratch::named("preferences-foreign")?;
    let other = dir.file("other.txt");
    std::fs::write(&other, "something else\nengine C:\\evil.exe\n")?;
    assert_eq!(read(&other), Preferences::default());
    let odd = dir.file("odd.txt");
    std::fs::write(
        &odd,
        "frameworks-preferences 1\nengine \nunknown thing\ncontrast loud\nproject D:\\game\n",
    )?;
    let held = read(&odd);
    assert_eq!(held.engine, None);
    assert_eq!(held.contrast, Contrast::Standard);
    assert_eq!(held.project, Some(PathBuf::from(r"D:\game")));
    assert_eq!(read(&dir.file("missing.txt")), Preferences::default());
    Ok(())
}

#[test]
fn a_path_that_cannot_be_one_line_is_refused_and_nothing_is_written() -> Outcome {
    let folder = Scratch::named("preferences-refused")?;
    let file = folder.file("preferences.txt");
    let broken = Preferences {
        engine: Some(PathBuf::from("a\nb")),
        ..Preferences::default()
    };
    assert!(write(&file, &broken, Expect::Absent).is_err());
    assert!(!file.exists());
    Ok(())
}
