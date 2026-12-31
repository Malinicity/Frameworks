//! The crate a store built last, linted as a game lints it: every warning an
//! error, and none of the settings this repository gives its own code.

use crate::support::Outcome;
use std::fs;
use std::path::Path;
use std::process::Command;

/// What `cargo clippy --all-targets -- -D warnings` says of the generated
/// crate of the debug store at `store`, which the caller keeps to itself.
pub fn clean(store: &Path) -> Outcome {
    // A directory of its own: its empty settings are the ones clippy reads, and
    // what is checked once is kept for the next crate.
    let held = store.with_file_name("game-lint");
    fs::create_dir_all(&held)?;
    fs::write(held.join("clippy.toml"), "")?;
    let crates = store.join("crates/debug");
    let run = Command::new(env!("CARGO"))
        .args(["clippy", "--locked", "--offline", "--all-targets"])
        .args(["--message-format=short", "--target-dir"])
        .arg(&held)
        .args(["--", "-D", "warnings"])
        .env("CLIPPY_CONF_DIR", &held)
        .current_dir(&crates)
        .output()?;
    if !run.status.success() {
        return Err(String::from_utf8_lossy(&run.stderr).into_owned().into());
    }
    Ok(())
}
