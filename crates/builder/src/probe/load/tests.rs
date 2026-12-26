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
    let program = root.join("silent");
    crate::fake::program(&program, "fn main() {}")?;
    let engine = Engine {
        path: program,
        sum: 0,
        version: String::new(),
    };
    let library = root.join("frameworks_game_1.so");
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
    let missing = root.join("frameworks_game_2.so");
    assert!(verify(&root, &missing, held, &engine, ROWS, &idle).is_err());
    assert_eq!(
        fs::read_dir(&root)?.count(),
        2,
        "a scratch project was left"
    );
    Ok(())
}
/// What the engine says of `rows`: its exit code and everything it printed.
fn asked(root: &std::path::Path, rows: &str) -> Result<(Option<i32>, String), std::io::Error> {
    fs::write(root.join("expected.tsv"), rows)?;
    let godot = crate::environment::engine_path(None).map_err(std::io::Error::other)?;
    let mut command = std::process::Command::new(godot);
    command.args(crate::development::arguments(
        root,
        crate::development::Operation::Contract,
    ));
    let answer = command.output()?;
    let said = [answer.stdout.as_slice(), &answer.stderr].concat();
    Ok((
        answer.status.code(),
        String::from_utf8_lossy(&said).into_owned(),
    ))
}

/// A missing symbol, another signature, a short or unknown row and a partial answer are all
/// refused; no receipt is left by any of them.
#[test]
fn a_library_that_does_not_register_the_contract_is_refused() -> Outcome {
    let root = fresh("contract")?;
    crate::development::lay_out(&root, &[])?;
    let good = "C\tFrameworksControl\tRefCounted\t\t\t\n\
                M\tFrameworksControl\tvoid_result\t\t0\t0\n\
                M\tFrameworksBridge\tset_value\t2\t0\t0\n\
                M\tFrameworksBridge\tget_value\t\t2\t0\n";
    let (code, said) = asked(&root, good)?;
    assert_eq!(code, Some(0), "{said}");
    assert_eq!(
        fs::read_to_string(root.join("receipt.txt"))?.trim_end(),
        "4"
    );
    let refused = [
        "C\tMissingClass\tRefCounted\t\t\t\n",
        "C\tNode\tObject\t\t\t\n",
        "C\tFrameworksControl\tNode\t\t\t\n",
        "M\tFrameworksControl\tabsent\t\t0\t0\n",
        "M\tFrameworksBridge\tset_value\t4\t0\t0\n",
        "M\tFrameworksBridge\tget_value\t\t4\t0\n",
        "M\tFrameworksBridge\tget_value\t\t2\t1\n",
        "S\tFrameworksControl\tabsent\t\t\t\n",
        "X\tFrameworksControl\tvoid_result\t\t0\t0\n",
        "C\tFrameworksControl\tRefCounted\t\t\n",
        "C\tFrameworksControl\tRefCounted\t\t\t\nM\tFrameworksControl\tabsent\t\t0\t0\n",
    ];
    for row in refused {
        fs::remove_file(root.join("receipt.txt")).or_else(|error| {
            (error.kind() == std::io::ErrorKind::NotFound)
                .then_some(())
                .ok_or(error)
        })?;
        let (code, said) = asked(&root, row)?;
        assert_eq!(code, Some(1), "{row:?} {said}");
        assert!(!root.join("receipt.txt").exists(), "{row:?}");
    }
    // A default is data: one that would make an object is not read.
    let made = "P\tFrameworksControl\tabsent\t24\t\tObject(Node)\n";
    let (code, said) = asked(&root, made)?;
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("may not make an object"), "{said}");
    Ok(())
}

/// A file that is not a library of this contract proves nothing with the real engine either.
#[test]
fn a_wrong_library_is_refused_by_the_engine() -> Outcome {
    let root = fresh("wrong")?;
    let library = root.join("frameworks_game_1.so");
    fs::write(&library, b"not a library")?;
    let mut hash = compiler::Fnv::new();
    hash.feed(b"not a library");
    let idle = AtomicBool::new(false);
    let engine = crate::environment::Engine::capture(None, &idle);
    let engine = engine.map_err(StoreError::from)?;
    let outcome = verify(&root, &library, (13, hash.finish()), &engine, ROWS, &idle);
    assert!(
        matches!(outcome, Err(StoreError::Rejected(_))),
        "{outcome:?}"
    );
    Ok(())
}

#[test]
fn a_variant_result_does_not_satisfy_a_void_contract() -> Outcome {
    let root = fresh("signature")?;
    let godot = crate::environment::engine_path(None)?;
    crate::development::lay_out(&root, &[])?;
    for (row, code) in [
        ("M\tFrameworksControl\tvariant_result\t\t0\t0\n", 1),
        ("M\tFrameworksControl\tvoid_result\t\t0\t0\n", 0),
    ] {
        fs::write(root.join("expected.tsv"), row)?;
        let mut command = std::process::Command::new(&godot);
        command.args(crate::development::arguments(
            &root,
            crate::development::Operation::Contract,
        ));
        let answer = command.output()?;
        assert_eq!(answer.status.code(), Some(code), "{answer:?}");
    }
    Ok(())
}
