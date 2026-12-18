//! Generated functions against equivalent handwritten Rust.
//!
//! Both sides are compiled by the same rustc, in the same crate, with the same
//! release profile, and called from one harness that counts heap allocations.
//! The handwritten side makes the same checks (checked arithmetic, the same
//! comparisons) and nothing else.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use builder::{Profile, Store};
use compiler::Generated;
use engine::{generated, repository};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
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

fn copy_crate(from: &Path, to: &Path) -> Outcome {
    for item in ["Cargo.toml", "Cargo.lock"] {
        fs::copy(from.join(item), to.join(item))?;
    }
    fs::create_dir_all(to.join("src"))?;
    for entry in fs::read_dir(from.join("src"))? {
        let entry = entry?;
        fs::copy(entry.path(), to.join("src").join(entry.file_name()))?;
    }
    Ok(())
}

#[test]
fn generated_functions_are_measured_against_handwritten_rust() -> Outcome {
    let generated = generated()?;
    let root = repository().join("target/game-perf");
    let store = Store::open(&root)?;
    store.build(&generated, Profile::Release, &AtomicBool::new(false))?;
    let origin = store.crate_dir(&generated, Profile::Release);
    let scratch = repository().join("target/game-perf-pair");
    fs::create_dir_all(scratch.join("examples"))?;
    copy_crate(&origin, &scratch)?;
    let harness = include_str!("perf/pair.rs")
        .replace("POLY_NAME", &name_of(&generated, "poly")?)
        .replace("COUNT_NAME", &name_of(&generated, "sum_to_million")?)
        .replace("TWICE_NAME", &name_of(&generated, "twice")?)
        .replace("FILL_NAME", &name_of(&generated, "fill")?);
    fs::write(scratch.join("examples/pair.rs"), harness)?;
    let cargo = match std::env::var("CARGO") {
        Ok(program) => program,
        Err(_) => String::from("cargo"),
    };
    let run = Command::new(cargo)
        .args([
            "run",
            "--release",
            "--locked",
            "--offline",
            "--example",
            "pair",
        ])
        .current_dir(&scratch)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .output()?;
    let text = String::from_utf8_lossy(&run.stdout);
    fs::write(root.join("pair.log"), text.as_bytes())?;
    if !run.status.success() {
        return Err(String::from_utf8_lossy(&run.stderr).into_owned().into());
    }
    assert!(
        text.contains("poly allocations per call: generated 0 handwritten 0"),
        "the arithmetic path allocates"
    );
    assert!(
        text.contains("count allocations per call: generated 0 handwritten 0"),
        "the loop allocates"
    );
    Ok(())
}
