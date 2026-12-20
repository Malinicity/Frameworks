use super::{Fade, Favorite, Preferences, read, write};
use crate::theme::Contrast;
use std::error::Error;
use std::path::PathBuf;
use visual::document::GraphId;
use visual::graph::Position;
use visual::semantic::Mark;

type Outcome = Result<(), Box<dyn Error>>;

fn folder(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let dir = std::env::temp_dir().join(["frameworks-preferences-", name].concat());
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[test]
fn everything_the_user_chose_comes_back() -> Outcome {
    let file = folder("round-trip")?.join("preferences.txt");
    let chosen = Preferences {
        contrast: Contrast::High,
        jump_to_errors: true,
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
    write(&file, &chosen).map_err(|error| error.message())?;
    assert_eq!(read(&file), chosen);
    write(&file, &Preferences::default()).map_err(|error| error.message())?;
    assert_eq!(read(&file), Preferences::default());
    Ok(())
}

#[test]
fn a_file_written_before_paths_existed_still_reads() -> Outcome {
    let file = folder("legacy")?.join("preferences.txt");
    std::fs::write(&file, "frameworks-preferences 1\ncontrast high\n")?;
    let held = read(&file);
    assert_eq!(held.contrast, Contrast::High);
    assert_eq!((held.engine, held.project), (None, None));
    Ok(())
}

#[test]
fn a_file_that_is_not_ours_or_a_line_that_is_not_understood_is_not_trusted() -> Outcome {
    let dir = folder("foreign")?;
    let other = dir.join("other.txt");
    std::fs::write(&other, "something else\nengine C:\\evil.exe\n")?;
    assert_eq!(read(&other), Preferences::default());
    let odd = dir.join("odd.txt");
    std::fs::write(
        &odd,
        "frameworks-preferences 1\nengine \nunknown thing\ncontrast loud\nproject D:\\game\n",
    )?;
    let held = read(&odd);
    assert_eq!(held.engine, None);
    assert_eq!(held.contrast, Contrast::Standard);
    assert_eq!(held.project, Some(PathBuf::from(r"D:\game")));
    assert_eq!(read(&dir.join("missing.txt")), Preferences::default());
    Ok(())
}

#[test]
fn a_path_that_cannot_be_one_line_is_refused_and_nothing_is_written() -> Outcome {
    let file = folder("refused")?.join("preferences.txt");
    let broken = Preferences {
        engine: Some(PathBuf::from("a\nb")),
        ..Preferences::default()
    };
    assert!(write(&file, &broken).is_err());
    assert!(!file.exists());
    Ok(())
}
