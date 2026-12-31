//! A run guards `project.godot`, which the first import writes its defaults to.

use super::{Outcome, fresh, generation};
use compiler::Contract;
use std::fs;

#[test]
fn a_project_never_imported_can_be_imported_while_the_run_guards_it() -> Outcome {
    let root = fresh("defaults")?;
    let game = root.join("game");
    fs::create_dir(&game)?;
    fs::write(game.join("project.godot"), "config_version=5\n")?;
    let selected = crate::install::Project::capture(&game)?;
    let built = generation(&root.join("store"), 1, b"library")?;
    let held = crate::install::install_for_run(
        &built,
        selected.dir(),
        Some(&selected),
        &Contract::default(),
    )?;
    // What `import` writes before it starts the engine.
    crate::project::embed_by_default(selected.dir(), &selected.dir().join(".godot"))?;
    held.check()?;
    let settings = fs::read_to_string(game.join("project.godot"))?;
    assert!(
        settings.contains("gltf/embedded_image_handling"),
        "{settings}"
    );
    // What was selected before the defaults were written is not what is there now: one whose
    // settings somebody changed is another project, whoever changed them.
    let settled = crate::install::Project::capture(&game)?;
    assert_ne!(selected, settled);
    // The installation hands back the project as it is now.
    assert_eq!(held.project(), Some(&settled));
    drop(held);
    fs::write(
        game.join("project.godot"),
        settings + "\n[display]\n\nx=1\n",
    )?;
    assert_ne!(settled, crate::install::Project::capture(&game)?);
    Ok(())
}
