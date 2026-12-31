use super::{Made, Settings};
use crate::studio::build::Library;
use crate::studio::build::project::Folder;
use crate::studio::build::tests::gates::generation;
use builder::ExportError;
use compiler::Contract;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[test]
fn installing_into_a_project_never_imported_leaves_the_export_current() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/release-settled");
    let told = |error: std::io::Error| error.to_string();
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(told(error)),
    }
    let game = root.join("game");
    fs::create_dir_all(&game).map_err(told)?;
    fs::write(game.join("project.godot"), "config_version=5\n").map_err(told)?;
    let mut settings = Settings::of(&game)?;
    let built = generation(&root.join("store"))?;
    let chosen = &settings.project;
    let contract = Contract::default();
    let installed = builder::install_for_run(&built, chosen.dir(), Some(chosen), &contract);
    let made = Made {
        generation: Some(built.clone()),
        notes: Vec::new(),
        installed: Some(Arc::new(Library {
            installed: installed.map_err(told)?,
            scratch: None,
            _built: built,
        })),
        code: None,
        folder: Folder::of(&game).ok_or("no folder")?,
        closed: Vec::new(),
    };
    settings.installed_in(&made);
    let cancel = AtomicBool::new(false);
    let asked = made.unchanged(&settings, false, &cancel);
    asked.map_err(|error| error.to_string())
}

#[test]
fn a_game_is_packaged_only_from_the_project_as_it_was_built() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/release-pinned");
    let told = |error: std::io::Error| error.to_string();
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(told(error)),
    }
    fs::create_dir_all(&root).map_err(told)?;
    let write = |name: &str, text: &str| fs::write(root.join(name), text).map_err(told);
    write("project.godot", "config_version=5\n")?;
    write("export_presets.cfg", "[preset.0]\n")?;
    // Named as a command line would name it, not as the folder names itself.
    let settings = Settings::of(&root)?;
    let made = Made {
        generation: None,
        notes: Vec::new(),
        installed: None,
        code: None,
        folder: Folder::of(&root).ok_or("no folder")?,
        closed: Vec::new(),
    };
    let cancel = AtomicBool::new(false);
    let asked = |placed| made.unchanged(&settings, placed, &cancel);
    let holds = || asked(false).is_ok() && asked(true).is_ok();
    let refused = || matches!(asked(true), Err(ExportError::Refused(_)));
    assert!(holds());
    write("export_presets.cfg", "[preset.0]\nrunnable=false\n")?;
    assert!(refused());
    write("export_presets.cfg", "[preset.0]\n")?;
    write("project.godot", "config_version=5\n[application]\n")?;
    assert!(refused());
    write("project.godot", "config_version=5\n")?;
    write("new.fwdoc", "")?;
    assert!(refused());
    fs::remove_file(root.join("new.fwdoc")).map_err(told)?;
    fs::create_dir(root.join("frameworks_generated")).map_err(told)?;
    assert!(refused());
    fs::remove_dir(root.join("frameworks_generated")).map_err(told)?;
    assert!(holds());
    // A cancellation stops the export until the files are in their place.
    cancel.store(true, std::sync::atomic::Ordering::Release);
    assert!(matches!(asked(false), Err(ExportError::Cancelled)));
    assert!(asked(true).is_ok());
    Ok(())
}
