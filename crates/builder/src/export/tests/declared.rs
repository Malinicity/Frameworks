//! A game written by hand is proven by the libraries its project declares.

use super::{ExportError, Outcome, check, folder};
use crate::export::declared;
use crate::store::Profile;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const DESCRIPTOR: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\n\n[libraries]\n; built by the author\nwindows.debug.x86_64 = \"res://bin/mine_debug.dll\"\nwindows.release.x86_64 = \"mine_release.dll\"\nlinux.release.x86_64 = \"res://bin/libmine.so\"\n";
const DEBUG: &str = "mine_debug.dll";
const RELEASE: &str = "mine_release.dll";

fn project(case: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = folder(case)?;
    fs::create_dir_all(root.join("bin"))?;
    fs::write(root.join("mine.gdextension"), DESCRIPTOR)?;
    fs::write(root.join("bin").join(DEBUG), "debug built")?;
    fs::write(root.join(RELEASE), "release built")?;
    Ok(root)
}

/// Whether a game holding `files`, each a name and what it holds, is accepted.
fn accepted(
    case: &str,
    project: &Path,
    profile: Profile,
    files: &[(&str, &str)],
) -> Result<Result<(), ExportError>, Box<dyn std::error::Error>> {
    let out = folder(case)?;
    for (name, text) in files {
        fs::write(out.join(name), text)?;
    }
    let names: Vec<PathBuf> = files.iter().map(|(name, _)| PathBuf::from(name)).collect();
    let own = declared::libraries(project, profile, &AtomicBool::new(false))?;
    Ok(check(&out, &names, None, &own))
}

#[test]
fn a_game_written_by_hand_holds_the_library_of_its_mode() -> Outcome {
    let project = project("declared-held")?;
    let game = [(DEBUG, "debug built")];
    accepted("held-debug", &project, Profile::Debug, &game)??;
    let game = [(RELEASE, "release built")];
    accepted("held-release", &project, Profile::Release, &game)??;
    Ok(())
}

#[test]
fn a_stale_missing_or_different_library_is_refused() -> Outcome {
    let project = project("declared-refused")?;
    for (case, files) in [
        ("missing", &[][..]),
        ("stale", &[(DEBUG, "debug built earlier")][..]),
        ("other-mode", &[(RELEASE, "release built")][..]),
        ("other-name", &[("any.dll", "debug built")][..]),
    ] {
        let answer = accepted(
            &["refused-", case].concat(),
            &project,
            Profile::Debug,
            files,
        )?;
        assert!(
            matches!(&answer, Err(ExportError::Refused(why)) if why.contains(DEBUG)),
            "{case}: {answer:?}"
        );
    }
    Ok(())
}

#[test]
fn a_declared_library_that_was_not_built_is_refused_before_the_export() -> Outcome {
    let project = project("declared-unbuilt")?;
    fs::remove_file(project.join(RELEASE))?;
    let own = declared::libraries(&project, Profile::Release, &AtomicBool::new(false));
    assert!(
        matches!(&own, Err(ExportError::Refused(why)) if why.contains(RELEASE)),
        "no refusal"
    );
    Ok(())
}

#[test]
fn a_project_that_declares_no_library_needs_none() -> Outcome {
    let project = folder("declared-none")?;
    fs::write(project.join("project.godot"), "config_version=5\n")?;
    accepted("none-out", &project, Profile::Release, &[])??;
    Ok(())
}
