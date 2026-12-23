//! What is read of a project without asking the engine, and what an
//! interrupted sync leaves alone.

use super::Outcome;
use crate::studio::Studio;
use visual::catalog::Catalog;

#[test]
fn a_sync_whose_grant_is_gone_reads_nothing_of_the_project() -> Outcome {
    let scratch = crate::storage::tests::Scratch::new()?;
    std::fs::write(scratch.file("project.godot"), "config_version=5\n")?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.choose_project(Some(scratch.path().to_path_buf()));
    studio.allow_project()?;
    let warrant = studio.admitted().ok_or("not allowed")?;
    let folder = studio.project_folder().ok_or("no folder")?;
    // Withdrawn while the engine was describing itself.
    std::fs::remove_file(studio.preferences.clone().ok_or("no preferences")?)?;
    let catalog = Catalog::new("engine", Vec::new(), Vec::new()).ok_or("not well formed")?;
    let asked = (
        Some(&warrant),
        &folder,
        super::super::scripts::Ours::default(),
    );
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let read = super::super::fetch::of_project((scratch.path(), None), asked, catalog, &cancel);
    assert_eq!(read.err().as_deref(), Some(crate::studio::trust::SAFE_MODE));
    Ok(())
}

#[test]
fn opening_reads_the_stored_catalog_and_starts_no_engine() -> Outcome {
    use crate::studio::welcome::document::tests::{ENGINE, keep};
    let scratch = crate::storage::tests::Scratch::new()?;
    let store = scratch.file("builds");
    // Asking for the engine in use would take the newest snapshot of any
    // version once no engine answers; a passive read takes only a 4.8.
    keep(&store, "0a", ENGINE, 100)?;
    keep(&store, "0b", "Godot Engine v4.9.stable.test", 0)?;
    let settings = "config_version=5\n\n[input]\n\njump={\n\"events\": []\n}\n";
    std::fs::write(scratch.file("project.godot"), settings)?;
    let folder = crate::studio::build::project::Folder::of(scratch.path()).ok_or("no folder")?;
    let idle = std::sync::atomic::AtomicBool::new(false);
    let held = super::super::fetch::passive(&store, Some(&folder), &idle);
    let held = held.ok_or("nothing was read")?;
    assert_eq!(held.catalog().engine(), ENGINE);
    assert!(held.exact().is_none(), "no engine vouched for it");
    assert!(!held.holds_classes());
    assert_eq!(held.0.reading, super::super::Reading::Alone);
    assert!(held.0.actions.iter().any(|action| action == "jump"));
    Ok(())
}
