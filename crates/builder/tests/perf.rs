//! Generated functions against equivalent handwritten Rust.
//!
//! Both sides are compiled by the same rustc, in the same crate, with the same
//! release profile, and called from one harness that counts heap allocations.
//! The handwritten side makes the same checks (checked arithmetic, the same
//! comparisons) and nothing else.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "perf/report.rs"]
mod report;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use builder::{Profile, Store};
use compiler::{Generated, Origin};
use engine::{generated, repository};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{SystemTime, UNIX_EPOCH};
use support::{Made, Outcome};

/// The name Rust gives the function of the document that starts with `prefix`.
fn name_of(generated: &Generated, prefix: &str) -> Made<String> {
    let file = generated
        .files
        .iter()
        .find(|item| item.path == "src/functions.rs")
        .ok_or("no functions file")?;
    let marker = ["pub fn ", prefix, "_"].concat();
    let at = file.text.find(&marker).ok_or("function not generated")?;
    let rest = file.text.get(at + 7..).ok_or("cut short")?;
    let end = rest.find('(').ok_or("no parameters")?;
    Ok(rest.get(..end).ok_or("cut short")?.to_string())
}

/// The files are written, not copied: a copy keeps the time of its original,
/// and cargo would then keep what it last built here from other sources.
fn copy_crate(from: &Path, to: &Path) -> Outcome {
    for item in ["Cargo.toml", "Cargo.lock"] {
        fs::write(to.join(item), fs::read(from.join(item))?)?;
    }
    fs::create_dir_all(to.join("src"))?;
    for entry in fs::read_dir(from.join("src"))? {
        let entry = entry?;
        fs::write(
            to.join("src").join(entry.file_name()),
            fs::read(entry.path())?,
        )?;
    }
    Ok(())
}

/// The node a fault of the harness was raised at adds two numbers.
fn raised_by_an_addition(generated: &Generated, log: &str, name: &str) -> Outcome {
    let line = log
        .lines()
        .find_map(|held| held.strip_prefix(&["FAULT\t", name, "\t"].concat()))
        .ok_or("the harness did not say where it failed")?;
    let site: u32 = line.trim().parse()?;
    let origin = generated.map.origin(site);
    assert!(matches!(origin, Some(Origin::Node { .. })), "{origin:?}");
    let position = generated
        .positions()
        .into_iter()
        .find(|held| held.site.number() == site && held.stop)
        .ok_or("the site has no line")?;
    let file = generated
        .files
        .iter()
        .find(|held| held.path == position.file)
        .ok_or("no file")?;
    let at = usize::try_from(position.line)?.saturating_sub(1);
    let text = file.text.lines().nth(at).ok_or("no line")?;
    assert!(text.contains("support::add("), "{name}: {text}");
    Ok(())
}

/// The whole table of nine series. A measurement, not part of the general verification: run it
/// when the emitter or a measured path changes, with
/// `cargo test --locked -p builder --test perf -- --ignored`.
/// `FRAMEWORKS_PERF_SERIES` runs one series alone, to look into it, and never stands for the table.
#[test]
#[ignore = "a measurement, run on request"]
fn generated_functions_are_measured_against_handwritten_rust() -> Outcome {
    let generated = generated()?;
    let root = repository().join("target/game-store-release");
    let store = Store::open(&root)?;
    store.build(&generated, Profile::Release, &AtomicBool::new(false))?;
    let origin = store.crate_dir(Profile::Release);
    let scratch = repository().join("target/game-perf-pair");
    if scratch.exists() {
        fs::remove_dir_all(&scratch)?;
    }
    let example = scratch.join("examples/pair");
    fs::create_dir_all(&example)?;
    copy_crate(&origin, &scratch)?;
    let harness = include_str!("perf/pair.rs")
        .replace("POLY_NAME", &name_of(&generated, "poly")?)
        .replace("COUNT_NAME", &name_of(&generated, "sum_to_million")?)
        .replace("TWICE_NAME", &name_of(&generated, "twice")?)
        .replace("FILL_NAME", &name_of(&generated, "fill")?);
    fs::write(example.join("main.rs"), harness)?;
    fs::write(example.join("hand.rs"), include_str!("perf/hand.rs"))?;
    let cargo = match std::env::var("CARGO") {
        Ok(program) => program,
        Err(_) => String::from("cargo"),
    };
    let only = std::env::var("FRAMEWORKS_PERF_SERIES").ok();
    let mut command = Command::new(cargo);
    command.args([
        "run",
        "--release",
        "--locked",
        "--offline",
        "--example",
        "pair",
    ]);
    command.args(["--target", "x86_64-unknown-linux-gnu"]);
    if let Some(name) = &only {
        command.args(["--", name]);
    }
    let run = command
        .current_dir(&scratch)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .output()?;
    let log = String::from_utf8(run.stderr)?;
    // Every run keeps its own files: a repeated one replaces nothing.
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_secs()
        .to_string();
    let stem = match only {
        Some(_) => "pair-filtered-",
        None => "pair-",
    };
    let kept = |end: &str| root.join([stem, &stamp, end].concat());
    fs::write(kept(".stderr.log"), &log)?;
    fs::write(kept(".tsv"), &run.stdout)?;
    if !run.status.success() {
        return Err(log.into());
    }
    let expected: Vec<report::Series> = report::SERIES
        .into_iter()
        .filter(|held| only.as_deref().is_none_or(|name| name == held.0))
        .collect();
    let samples = report::parse(&String::from_utf8(run.stdout)?, &expected)?;
    let processor = log
        .lines()
        .find_map(|held| held.strip_prefix("PROCESSOR\t"))
        .ok_or("the harness did not say which processor it ran on")?;
    let summary = report::summary(&samples, &expected)?;
    let summary = ["processor ", processor, "\n", &summary].concat();
    fs::write(kept("-summary.txt"), &summary)?;
    assert!(report::allocation_free(&samples), "{summary}");
    raised_by_an_addition(&generated, &log, "twice")?;
    raised_by_an_addition(&generated, &log, "poly")?;
    assert!(
        only.is_none(),
        "a filtered run is not the measurement:\n{summary}"
    );
    Ok(())
}
