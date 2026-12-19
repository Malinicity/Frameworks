//! What the load check refuses before any library is trusted.

use super::verify;
use crate::environment::Engine;
use crate::store::StoreError;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn fresh(name: &str) -> std::io::Result<PathBuf> {
    let base = std::env::temp_dir().join(["frameworks-probe-", name].concat());
    loop {
        let root = crate::paths::sibling(&base)?;
        match fs::create_dir(&root) {
            // Left by an ended process that had this process id.
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            made => return made.map(|()| root),
        }
    }
}

const ROWS: &str = "C\tFunctions\tRefCounted\t\t\t\n";

#[test]
fn an_engine_that_exits_without_a_receipt_proves_nothing() -> Outcome {
    let root = fresh("silent")?;
    let program = root.join("silent.cmd");
    fs::write(&program, "@exit /b 0\r\n")?;
    let engine = Engine {
        path: program,
        sum: 0,
        version: String::new(),
    };
    let library = root.join("frameworks_game_1.dll");
    fs::write(&library, b"not a library")?;
    let mut hash = compiler::Fnv::new();
    hash.feed(b"not a library");
    let held = (13, hash.finish());
    let idle = AtomicBool::new(false);
    let outcome = verify(&root, &library, held, &engine, ROWS, &idle);
    assert!(
        matches!(outcome, Err(StoreError::Rejected(_))),
        "{outcome:?}"
    );
    // A library that is not the one described is not even tried.
    let outcome = verify(&root, &library, (13, 1), &engine, ROWS, &idle);
    assert!(
        matches!(outcome, Err(StoreError::Refused(_))),
        "{outcome:?}"
    );
    let missing = root.join("frameworks_game_2.dll");
    assert!(verify(&root, &missing, held, &engine, ROWS, &idle).is_err());
    assert_eq!(
        fs::read_dir(&root)?.count(),
        2,
        "a scratch project was left"
    );
    Ok(())
}
#[test]
fn a_variant_result_does_not_satisfy_a_void_contract() -> Outcome {
    let root = fresh("signature")?;
    let godot = crate::environment::engine_path(None)?;
    fs::write(root.join("project.godot"), super::PROJECT)?;
    let control = super::SCRIPT.replace("ClassDB.API_EXTENSION", "ClassDB.API_CORE");
    fs::write(root.join("control.gd"), control)?;
    for (row, code) in [
        ("M\tObject\tget\t21\t0\t0\n", 4),
        ("M\tObject\tset\t21,0\t0\t0\n", 0),
    ] {
        fs::write(root.join("expected.tsv"), row)?;
        let mut command = std::process::Command::new(&godot);
        command
            .arg("--headless")
            .arg("--path")
            .arg(&root)
            .args(["--script", "res://control.gd"]);
        let answer = command.output()?;
        assert_eq!(answer.status.code(), Some(code), "{answer:?}");
    }
    Ok(())
}
