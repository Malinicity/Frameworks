//! What Run imports before the game starts, and what it refuses.

use super::*;

/// An empty folder of the temporary one.
fn emptied(name: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

const DOT: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"4\" height=\"4\"><rect width=\"4\" height=\"4\"/></svg>\n";

/// A project whose main scene shows `dot.svg`.
const PICTURED: [(&str, &str); 3] = [
    (
        "project.godot",
        "[application]\nrun/main_scene=\"res://main.tscn\"\n",
    ),
    (
        "main.tscn",
        "[gd_scene format=3]\n\n[ext_resource type=\"Texture2D\" path=\"res://dot.svg\" id=\"1\"]\n\n[node name=\"Main\" type=\"Sprite2D\"]\ntexture = ExtResource(\"1\")\n",
    ),
    ("dot.svg", DOT),
];

fn logged(program: &str, arguments: &[&str], log: &Path) -> Launch {
    Launch {
        log: log.to_path_buf(),
        ..launch(program, arguments)
    }
}

/// Run the project as Run does: imported first when the builder says so.
fn played(engine: &str, project: &Path) -> Result<Option<Event>, Box<dyn std::error::Error>> {
    played_to(engine, project, &project.join("game.log"))
}

/// As [`played`], with what the game says written to `log`.
fn played_to(
    engine: &str,
    project: &Path,
    log: &Path,
) -> Result<Option<Event>, Box<dyn std::error::Error>> {
    let path = project.to_str().ok_or("the folder has no name")?;
    let import = builder::never_imported(project).then(|| project.to_path_buf());
    let handle = Handle::start(
        logged(
            engine,
            &["--headless", "--path", path, "--quit-after", "3"],
            log,
        ),
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        Before {
            import,
            shared: false,
            warrant: None,
        },
        None,
    )?;
    Ok(answer(&handle, Command::Resume))
}

/// A project whose import Godot has not finished has no picture to give its
/// game, with or without the folder Godot makes for what it imports.
#[test]
fn a_project_never_imported_is_imported_before_its_game_starts() -> Outcome {
    let engine = std::env::var("GDRUST_GODOT_BIN")?;
    for partial in [false, true] {
        let name = if partial {
            "frameworks-run-partial"
        } else {
            "frameworks-run-unimported"
        };
        let project = emptied(name)?;
        for (name, text) in PICTURED {
            std::fs::write(project.join(name), text)?;
        }
        if partial {
            std::fs::create_dir_all(project.join(".godot/imported"))?;
        }
        assert!(builder::never_imported(&project), "partial: {partial}");
        let record = project.join(".godot/frameworks-import-ready");
        let mut written = None;
        for _ in 0..2 {
            let event = played(&engine, &project)?;
            assert!(
                matches!(
                    event,
                    Some(Event::Stopped {
                        stop: Stop::Exited(0),
                        ..
                    })
                ),
                "partial: {partial}, {event:?}"
            );
            assert!(!builder::never_imported(&project));
            // The second run imports nothing and leaves the record alone.
            let now = std::fs::metadata(&record)?.modified()?;
            assert_eq!(*written.get_or_insert(now), now);
        }
        std::fs::remove_dir_all(&project)?;
    }
    Ok(())
}
#[test]
fn a_project_that_cannot_be_imported_is_reported_and_its_game_does_not_start() -> Outcome {
    let project = emptied("frameworks-run-refused-import")?;
    let handle = Handle::start(
        launch("no-such-program-for-the-game", &[]),
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        Before {
            import: Some(project.clone()),
            shared: false,
            warrant: None,
        },
        None,
    )?;
    let event = answer(&handle, Command::Resume);
    assert!(
        matches!(&event, Some(Event::Failed(why)) if why.starts_with("Godot could not import")),
        "{event:?}"
    );
    assert!(builder::never_imported(&project));
    std::fs::remove_dir_all(&project)?;
    Ok(())
}

/// Godot ends well after losing a file: the game waits until the file is good.
#[test]
fn a_broken_picture_stops_every_run_until_it_is_repaired() -> Outcome {
    let engine = std::env::var("GDRUST_GODOT_BIN")?;
    let project = emptied("frameworks-run-broken-svg")?;
    for (name, text) in PICTURED {
        std::fs::write(project.join(name), text)?;
    }
    std::fs::write(project.join("dot.svg"), "not an svg")?;
    let log = project.join("game.log");
    // The first run and a second one with nothing changed.
    for turn in 0..2 {
        let event = played_to(&engine, &project, &log)?;
        assert!(
            matches!(&event, Some(Event::Failed(why)) if why.starts_with("Godot could not import")),
            "turn {turn}: {event:?}"
        );
        assert!(builder::never_imported(&project), "turn {turn}");
        assert!(!log.exists(), "turn {turn}: the game was started");
    }
    std::fs::write(project.join("dot.svg"), DOT)?;
    let event = played_to(&engine, &project, &log)?;
    assert!(
        matches!(
            event,
            Some(Event::Stopped {
                stop: Stop::Exited(0),
                ..
            })
        ),
        "{event:?}"
    );
    assert!(!builder::never_imported(&project));
    let said = std::fs::read_to_string(&log)?;
    assert!(!said.contains("ERROR:"), "{said}");
    // The control: with the imported picture gone the same game says it did not load.
    std::fs::remove_dir_all(project.join(".godot/imported"))?;
    let handle = Handle::start(
        logged(
            &engine,
            &[
                "--headless",
                "--path",
                project.to_str().ok_or("the folder has no name")?,
                "--quit-after",
                "3",
            ],
            &log,
        ),
        Vec::new(),
        Arc::<Sites>::default(),
        None,
        Before::default(),
        None,
    )?;
    answer(&handle, Command::Resume);
    let said = std::fs::read_to_string(&log)?;
    assert!(said.contains("ERROR:"), "{said}");
    std::fs::remove_dir_all(&project)?;
    Ok(())
}

/// Each negative costs the processes of the import and never one of the game.
#[test]
fn a_refused_import_asks_the_engine_and_never_starts_the_game() -> Outcome {
    // Writes down the request, the fourth word, in the project, the third.
    const ASKED: &str = concat!(
        "let words: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();\n",
        "let [_, _, project, asked, ..] = words.as_slice() else { std::process::exit(3) };\n",
        "let tries = std::path::Path::new(project).join(\"tries\");\n",
        "let line = [asked.as_encoded_bytes(), b\"\\n\"].concat();\n",
        "std::fs::OpenOptions::new()\n",
        "    .append(true)\n",
        "    .create(true)\n",
        "    .open(tries)\n",
        "    .and_then(|mut file| std::io::Write::write_all(&mut file, &line))\n",
        "    .ok();\n",
    );
    let cases = [
        ("lost", "eprintln!(\"ERROR: Failed to import dot.svg\");", 1),
        ("crashed", "std::process::exit(1);", 2),
    ];
    for (name, end, processes) in cases {
        let project = emptied(&["frameworks-run-counted-", name].concat())?;
        let engine = crate::storage::tests::fake_engine(&project, &[ASKED, end].concat())?;
        let engine = engine.to_str().ok_or("the folder has no name")?;
        let log = project.join("game.log");
        let event = played_to(engine, &project, &log)?;
        assert!(
            matches!(&event, Some(Event::Failed(why)) if why.starts_with("Godot could not import")),
            "{name}: {event:?}"
        );
        let asked = std::fs::read_to_string(project.join("tries"))?;
        assert_eq!(asked.lines().count(), processes, "{name}: {asked}");
        assert!(
            asked.lines().all(|line| line.trim() == "--import"),
            "{asked}"
        );
        assert!(!log.exists(), "{name}: the game was started");
        std::fs::remove_dir_all(&project)?;
    }
    Ok(())
}
