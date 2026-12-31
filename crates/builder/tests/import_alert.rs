//! An editor build of Godot that cannot load the project it is asked to import
//! runs the folder as a game, and says it has no main scene in an alert window
//! that `--headless` does not stop. The import must end by itself, and say why.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

/// An import that waits on a window is stopped here, and its engine with it.
const LIMIT: Duration = Duration::from_secs(40);

type Outcome = Result<(), Box<dyn Error>>;

/// Import a folder that holds `settings` as its `project.godot`, or none.
fn imported(name: &str, settings: Option<&str>) -> Result<std::io::Result<()>, Box<dyn Error>> {
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let engine = PathBuf::from(engine);
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    if let Some(settings) = settings {
        fs::write(root.join("project.godot"), settings)?;
    }
    let cancel = AtomicBool::new(false);
    let (done, waiting) = mpsc::channel::<()>();
    let answer = thread::scope(|scope| {
        let cancel = &cancel;
        scope.spawn(move || {
            if waiting.recv_timeout(LIMIT) == Err(RecvTimeoutError::Timeout) {
                cancel.store(true, Ordering::Release);
            }
        });
        let answer = builder::import(&engine, &root, cancel);
        drop(done);
        answer
    });
    Ok(answer)
}

fn refusal(answer: std::io::Result<()>) -> String {
    answer.map_or_else(|why| why.to_string(), |()| String::from("imported"))
}

#[test]
fn settings_the_engine_cannot_load_are_refused_and_no_window_waits() -> Outcome {
    let why = refusal(imported("import-unloadable", Some("config_version=99\n"))?);
    assert!(why.contains("config_version"), "{why}");
    Ok(())
}

#[test]
fn a_folder_with_no_settings_is_refused_before_the_engine_starts() -> Outcome {
    let why = refusal(imported("import-unsettled", None)?);
    assert!(why.contains("there is no project.godot"), "{why}");
    Ok(())
}

#[test]
fn a_project_with_no_main_scene_imports() -> Outcome {
    let why = refusal(imported("import-no-scene", Some("config_version=5\n"))?);
    assert_eq!(why, "imported");
    Ok(())
}
