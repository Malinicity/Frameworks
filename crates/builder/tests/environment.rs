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
use visual::graph::{Literal, Pin};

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
        Component::Linker,
        Component::SystemLibraries,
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

/// The generated game of one document: `answer()` returns 42 and `echo` needs a value.
fn proven() -> Made<compiler::Generated> {
    let mut fixture = support::Fixture::new(0x9f0)?;
    for (name, inputs) in [
        ("answer", Vec::new()),
        ("echo", vec![support::port("given", Literal::Integer(0))]),
    ] {
        let value = vec![support::port("value", Literal::Integer(0))];
        let mut body = fixture.function(name, inputs, value)?;
        let ret = fixture.returns(&mut body)?;
        let out = fixture.port_of(body.id, false, 0)?;
        let literal = fixture.literal_in(body.graph, Literal::Integer(42))?;
        fixture.connect_in(body.graph, (literal, Pin::Value), (ret, out))?;
        fixture.connect_in(body.graph, (body.entry, Pin::Next), (ret, Pin::Enter))?;
    }
    let input = compiler::Input::capture(&fixture.authoring, |_| None)?;
    Ok(compiler::compile(&input)?)
}

/// The environment is verified only by the result of the call in the engine that was asked.
#[test]
fn only_the_expected_answer_of_the_installed_generation_verifies_the_environment() -> Outcome {
    let root = scratch("builder-environment-proof")?;
    let generated = proven()?;
    let engine = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let engine = PathBuf::from(engine);
    let idle = AtomicBool::new(false);
    let prove = |method: &str, expected: &str, cancel: &AtomicBool| {
        builder::prove(&root, &engine, &generated, method, expected, cancel)
    };
    let identity = prove("answer", "42", &idle)?;
    assert!(identity.contains("engine "), "{identity}");
    // Again, with everything already there.
    assert_eq!(prove("answer", "42", &idle)?, identity);
    // Another answer, a method that is not there and one that needs a value prove nothing.
    for (method, expected, why) in [
        ("answer", "41", "PROOF 42"),
        ("nothing", "<null>", "no static method of no parameter"),
        ("echo", "<null>", "no static method of no parameter"),
    ] {
        let outcome = prove(method, expected, &idle);
        let told = match &outcome {
            Err(error) => error.to_string(),
            Ok(_) => String::new(),
        };
        assert!(told.contains(why), "{method}: {outcome:?}");
    }
    assert!(prove("answer", "42", &AtomicBool::new(true)).is_err());
    Ok(())
}

#[test]
fn a_missing_engine_is_told_and_a_cancelled_check_reports_nothing() -> Outcome {
    let root = scratch("builder-environment-engine")?;
    let idle = AtomicBool::new(false);
    let nowhere = root.join("godot");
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

/// The check runs when a build fails with nothing to point at: with a game that
/// links the cores it must not blame the machine for files it never wrote.
#[test]
fn a_game_with_the_cores_is_checked_with_them_in_place() -> Outcome {
    let root = scratch("builder-environment-cores")?;
    let sample = include_str!("../../../examples/action_sample/smith.fwdoc");
    let data = visual::document::decode(sample).map_err(|_| "the sample does not decode")?;
    let authoring = visual::authoring::Authoring::restore(&data).map_err(|_| "restore")?;
    let input = compiler::Input::capture(&authoring, |_| None)?;
    let generated = compiler::compile(&input)?;
    assert!(!generated.cores.is_empty());
    let idle = AtomicBool::new(false);
    let report = check(Purpose::Build, None, &root, Some(&generated), &idle)
        .map_err(|_| "the check did not run")?;
    assert!(report.ready(), "{:?}", report.findings);
    Ok(())
}
