//! What the engine converted for one library is not kept for another.

use super::{Outcome, fresh, generation, install};
use std::fs;

#[test]
fn another_library_drops_the_scenes_the_engine_converted_for_the_last_one() -> Outcome {
    let root = fresh("converted")?;
    let store = root.join("store");
    let project = root.join("project");
    install(&generation(&store, 1, b"first library")?, &project)?;
    let kept = project.join(".godot/exported/1");
    fs::create_dir_all(&kept)?;
    fs::write(kept.join("main.scn"), b"as the first library declared it")?;
    install(&generation(&store, 2, b"second library")?, &project)?;
    assert!(!kept.exists());
    Ok(())
}
