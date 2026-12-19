//! Four warm changes with the game in its real window, two of each class. The
//! build that warms them up runs hidden, so that four windows open and no more.
//!
//! `cargo test --locked -p editor measured_with_the_game_window -- --ignored`

use super::{Bench, Change, HIDDEN, Made, PROJECT, Size, summary};
use std::fs;
use std::path::{Path, PathBuf};

#[test]
#[ignore = "a measurement, run on request"]
fn four_changes_are_measured_with_the_game_window() -> Made<()> {
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/iteration-window");
    let root = std::path::absolute(root)?;
    let engine = PathBuf::from(engine);
    let mut bench = Bench::open(Size::Medium, false, root.clone(), &engine, HIDDEN)?;
    bench.attempt(Change::Cold)?;
    fs::write(root.join("game/project.godot"), PROJECT)?;
    let mut report = String::from("medium debug with the game window\n");
    for (class, change) in [("logic", Change::Logic), ("structural", Change::Structural)] {
        let held = [bench.attempt(change)?, bench.attempt(change)?];
        report.extend([class, "\n", &summary(&held)]);
    }
    fs::write(root.join("summary.txt"), report)?;
    Ok(())
}
