//! A project that Frameworks installed on Linux, brought to this system.

use super::{Outcome, SOURCES, fresh, generation, made, offered, state};
use crate::install::{EXT, OWNED, install};
use crate::manifest::library_name;
use crate::store::Profile;
use std::fs;
use std::path::PathBuf;

/// The project as the Linux version of Frameworks leaves it after a debug and a
/// release installation: its descriptor entries and its library names.
fn from_linux(name: &str) -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error>> {
    let root = fresh(name)?;
    let (store, project) = (root.join("store"), root.join("project"));
    install(
        &made(&store, 1, b"debug library", Profile::Debug, SOURCES)?,
        &project,
    )?;
    install(&generation(&store, 2, b"release library")?, &project)?;
    let descriptor = project.join(OWNED).join(EXT);
    let mut text = fs::read_to_string(&descriptor)?.replace("windows.", "linux.");
    for entry in fs::read_dir(project.join(OWNED))? {
        let folder = entry?.path();
        for number in 1..=2 {
            let windows = folder.join(library_name(number));
            if windows.is_file() {
                let linux = ["libframeworks_game_", &number.to_string(), ".so"].concat();
                text = text.replace(&library_name(number), &linux);
                fs::rename(windows, folder.join(linux))?;
            }
        }
    }
    fs::write(descriptor, text)?;
    Ok((store, project))
}

#[test]
fn a_project_installed_on_linux_takes_the_library_of_this_system() -> Outcome {
    let (store, project) = from_linux("moved")?;
    install(&generation(&store, 3, b"built here")?, &project)?;
    // The other profile was only built for Linux: nothing offers it here.
    let built = Some(library_name(3));
    assert_eq!(offered(&project), [built.clone(), None, built]);
    assert!(
        state(&project)
            .0
            .is_some_and(|text| !text.contains("linux."))
    );
    Ok(())
}

#[test]
fn a_linux_descriptor_that_someone_changed_is_still_refused() -> Outcome {
    let (store, project) = from_linux("moved-changed")?;
    let descriptor = project.join(OWNED).join(EXT);
    let changed = fs::read_to_string(&descriptor)? + "; mine\n";
    fs::write(&descriptor, &changed)?;
    let refused = install(&generation(&store, 3, b"built here")?, &project);
    assert!(refused.is_err_and(|error| error.to_string() == "the extension file was changed"));
    assert_eq!(fs::read_to_string(descriptor)?, changed);
    Ok(())
}
