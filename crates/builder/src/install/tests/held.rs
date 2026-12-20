//! Another process, a scanner for one, can hold a file an installation has to
//! replace and not let it be renamed over.

use super::{Outcome, fresh, generation};
use crate::install::install;
use crate::paths;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::time::Duration;

/// Reading and writing are shared, deleting and renaming over are not.
const HELD: u32 = 1 | 2;

#[test]
fn an_installation_waits_for_a_file_another_holds_for_a_moment() -> Outcome {
    let root = fresh("held-record")?;
    let project = root.join("project");
    let store = root.join("store");
    let first = generation(&store, 1, b"first library")?;
    let second = generation(&store, 2, b"second library")?;
    fs::create_dir_all(project.join(".godot"))?;
    install(&first, &project)?;
    let record = project.join("frameworks_generated/state/record");
    let holder = OpenOptions::new()
        .read(true)
        .share_mode(HELD)
        .open(&record)?;
    let installed = std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(holder);
        });
        install(&second, &project)
    })?;
    assert_eq!(fs::read(installed)?, b"second library");

    // One that does not let go is told, and the installation stays as it was.
    let holder = OpenOptions::new()
        .read(true)
        .share_mode(HELD)
        .open(&record)?;
    let refused = install(&first, &project);
    drop(holder);
    assert!(refused.is_err_and(|error| error.to_string().contains("rename")));
    assert_eq!(fs::read(install(&second, &project)?)?, b"second library");
    Ok(())
}

#[test]
fn a_change_made_while_waiting_is_not_written_over() -> Outcome {
    let root = fresh("held-changed")?;
    let file = root.join("file");
    fs::write(&file, b"before")?;
    let mut holder = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(HELD)
        .open(&file)?;
    let refused = std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            // Still held a while after the write, so that no attempt that looked
            // before it can rename after the release.
            let written = holder.write_all(b"theirs");
            std::thread::sleep(Duration::from_millis(200));
            written
        });
        paths::replace(&file, &root, Some(b"before"), Some(b"ours"))
    });
    assert!(refused.is_err_and(|error| error.to_string().contains("changed by someone else")));
    assert_eq!(fs::read(&file)?, b"theirs");
    Ok(())
}
