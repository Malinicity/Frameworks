//! The machine that runs these tests can author: its tools are found, proven to
//! link a program, and reported; nothing else is written.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use builder::{Component, Failure, FindingKind, Purpose, check};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use support::{Made, Outcome};

fn scratch(name: &str) -> Made<PathBuf> {
    let root = engine::repository().join("target").join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(root)
}

#[test]
fn this_machine_is_validated_by_a_real_link_and_offline_dependencies() -> Outcome {
    let root = scratch("builder-environment")?;
    let generated = engine::generated()?;
    let idle = AtomicBool::new(false);
    let report = check(Purpose::Build, None, &root, Some(&generated), &idle)
        .map_err(|_| "the check did not run")?;
    assert!(report.ready(), "{:?}", report.findings);
    assert!(report.identity.is_some());
    for wanted in [
        Component::Godot,
        Component::Rust,
        Component::Cargo,
        Component::Msvc,
        Component::Sdk,
    ] {
        let told = report
            .versions
            .iter()
            .any(|(component, version)| *component == wanted && !version.is_empty());
        assert!(told, "{wanted:?} in {:?}", report.versions);
    }
    for entry in fs::read_dir(&root)? {
        let name = entry?.file_name();
        let left = name.to_string_lossy().starts_with("environment-");
        assert!(!left, "{name:?} was left behind");
    }
    Ok(())
}

#[test]
fn a_missing_engine_is_told_and_a_cancelled_check_reports_nothing() -> Outcome {
    let root = scratch("builder-environment-engine")?;
    let idle = AtomicBool::new(false);
    let nowhere = root.join("godot.exe");
    let report = check(Purpose::RunPublished, Some(&nowhere), &root, None, &idle)
        .map_err(|_| "the check did not run")?;
    let [finding] = report.findings.as_slice() else {
        return Err("one finding expected".into());
    };
    assert_eq!(
        (finding.component, finding.kind),
        (Component::Godot, FindingKind::Missing)
    );

    let canceled = AtomicBool::new(true);
    let outcome = check(Purpose::Build, None, &root, None, &canceled);
    assert!(matches!(outcome, Err(Failure::Cancelled)), "{outcome:?}");
    Ok(())
}

#[test]
fn a_dependency_outside_the_approved_lock_is_told_as_missing() -> Outcome {
    let root = scratch("builder-environment-lock")?;
    let mut generated = engine::generated()?;
    let manifest = generated
        .files
        .iter_mut()
        .find(|file| file.path == "Cargo.toml")
        .ok_or("no manifest")?;
    manifest
        .text
        .push_str("\n[dependencies.serde]\nversion = \"1\"\n");
    let idle = AtomicBool::new(false);
    let report = check(Purpose::Build, None, &root, Some(&generated), &idle)
        .map_err(|_| "the check did not run")?;
    let told: Vec<_> = report
        .findings
        .iter()
        .map(|held| (held.component, held.kind))
        .collect();
    assert_eq!(told, [(Component::Dependencies, FindingKind::Missing)]);
    Ok(())
}
