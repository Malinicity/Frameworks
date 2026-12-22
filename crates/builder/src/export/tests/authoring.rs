//! What a project is authored with never reaches its game.

use super::{EXE, ExportError, Outcome, exported, folder, names, plain, read};
use crate::export::place::Staged;
use crate::export::{Order, chosen, deliver};
use crate::store::Profile;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

const MANIFEST: (&str, &str) = ("Game.fwks", "frameworks-project 1\n");

/// The preset asked of a project whose include filter is `include`.
fn asked(project: &Path, include: &str) -> Result<Result<String, String>, std::io::Error> {
    let presets = [
        "[preset.0]\nname=\"Game\"\nplatform=\"Windows Desktop\"\ninclude_filter=\"",
        include,
        "\"\nexclude_filter=\"*.fwks,*.fwdoc,*.md\"\n",
    ]
    .concat();
    fs::write(project.join("export_presets.cfg"), presets)?;
    let order = Order {
        project: project.to_path_buf(),
        profile: Profile::Release,
        preset: String::from("Game"),
        output: project.join(EXE),
        replace: false,
    };
    Ok(chosen(&order)
        .map(|preset| preset.include_filter)
        .map_err(|error| error.to_string()))
}

#[test]
fn a_project_with_a_manifest_refuses_a_preset_that_could_pack_authoring_files() -> Outcome {
    let project = folder("authoring-preset")?;
    fs::write(project.join(MANIFEST.0), MANIFEST.1)?;
    for pattern in [
        "*",
        "*.*",
        "res://*",
        "graphs/*",
        "graphs/",
        "*.f?ks",
        "*.fwdo*",
        "*.fwks",
        "Game.FWKS",
        "graphs/main.fwdoc",
        "*.md",
        "*_MIGRATION.md",
        "res://FRAMEWORKS_MIGRATION.md",
    ] {
        let why = asked(&project, &["*.csv, ", pattern].concat())?;
        let why: String = why.err().into_iter().collect();
        assert!(why.contains("preset Game includes "), "{pattern}: {why}");
        assert!(why.contains(pattern), "{pattern}: {why}");
    }
    for include in [
        "",
        "*.csv",
        "*.csv, data/*.json,",
        "credits.md, docs/notes.md",
    ] {
        assert_eq!(asked(&project, include)?, Ok(String::from(include)));
    }
    Ok(())
}

#[test]
fn a_project_without_a_manifest_keeps_its_include_filter() -> Outcome {
    let project = folder("authoring-consumer")?;
    fs::create_dir_all(project.join("folder.fwks"))?;
    assert_eq!(asked(&project, "*")?, Ok(String::from("*")));
    Ok(())
}

#[test]
fn a_loose_authoring_file_refuses_the_game_and_keeps_the_earlier_one() -> Outcome {
    for (case, loose) in [
        ("manifest", "Game.FWKS"),
        ("document", "graphs/main.fwdoc"),
        ("report", "FRAMEWORKS_MIGRATION.md"),
    ] {
        let target = folder(&["authoring-loose-", case].concat())?;
        exported(&target, false, &[(EXE, "earlier")], &plain)?;
        let earlier = names(&target)?;
        let mut staged = Staged::beside(&target)?;
        let files = [PathBuf::from(EXE), PathBuf::from(loose)];
        for file in &files {
            let path = staged.path.join(file);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(path, "new")?;
        }
        let to = (OsStr::new(EXE), true);
        let refused = deliver(&mut staged, &target, to, &files, (None, &[]), &|_| Ok(()));
        let name = loose.rsplit_once('/').map_or(loose, |(_, name)| name);
        assert!(
            matches!(&refused, Err(ExportError::Refused(why)) if why.contains(name)),
            "{case}: {refused:?}"
        );
        drop(staged);
        assert_eq!(read(&target, EXE).as_deref(), Some("earlier"), "{case}");
        assert_eq!(names(&target)?, earlier, "{case}");
    }
    Ok(())
}
