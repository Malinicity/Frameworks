//! Generations survive failure, interruption and cancellation.

#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
mod engine;
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use engine::{generated, repository};

use builder::{Failure, Level, Profile, Store, StoreError};
use compiler::{Generated, Origin};
use std::fs;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use support::{Made, Outcome};

/// The two tests that share the store take turns.
static SHARED: Mutex<()> = Mutex::new(());

/// The same program with one call into the support code misspelled, so rustc
/// rejects exactly one place that a node produced.
fn broken(good: &Generated) -> Made<Generated> {
    let mut bad = good.clone();
    let file = bad
        .files
        .iter_mut()
        .find(|item| item.path.ends_with("functions.rs"))
        .ok_or("no functions file")?;
    let at = file
        .text
        .find("support::add(")
        .ok_or("no checked addition")?;
    file.text.replace_range(at..at + 13, "support::adx(");
    Ok(bad)
}

#[test]
fn a_failed_build_keeps_the_last_good_generation_and_points_at_the_node() -> Outcome {
    let _turn = SHARED.lock().map_err(|_| "the store lock was poisoned")?;
    let good = generated()?;
    let root = repository().join("target/game-store-debug");
    let store = Store::open(&root)?;
    let built = store.build(&good, Profile::Debug, &AtomicBool::new(false))?;
    store.activate(&built.generation)?;

    let bad = broken(&good)?;
    let outcome = store.build(&bad, Profile::Debug, &AtomicBool::new(false));
    let Err(StoreError::Failed { report, .. }) = outcome else {
        assert!(outcome.is_err(), "the broken source built");
        return Err("the broken source failed for another reason than rustc".into());
    };
    assert!(!report.success);
    let error = report
        .diagnostics
        .iter()
        .find(|item| item.level == Level::Error && item.place.is_some())
        .ok_or("rustc reported no error with a place")?;
    let (file, place) = (
        error.file.as_deref().ok_or("no file")?,
        error.place.ok_or("no place")?,
    );
    let origin = bad
        .origin_at(file, place.start)
        .ok_or("the error maps to no node")?;
    assert!(matches!(origin, Origin::Node { .. }), "{origin:?}");
    assert_eq!(
        store.active()?,
        Some(built.generation.clone()),
        "the failed build moved the active generation"
    );

    let again = store.build(&good, Profile::Debug, &AtomicBool::new(false))?;
    assert!(again.reused, "an identical source is not built twice");
    assert_eq!(again.generation, built.generation);
    Ok(())
}

#[test]
fn an_interrupted_publication_is_discarded_and_a_lost_pointer_falls_back() -> Outcome {
    let _turn = SHARED.lock().map_err(|_| "the store lock was poisoned")?;
    let good = generated()?;
    let root = repository().join("target/game-store-debug");
    let store = Store::open(&root)?;
    let built = store.build(&good, Profile::Debug, &AtomicBool::new(false))?;
    let leftover = root.join("generations/9999.tmp");
    fs::create_dir_all(&leftover)?;
    fs::write(leftover.join("frameworks_game_9999.dll"), b"half")?;
    fs::write(root.join("active"), "424242")?;

    let reopened = Store::open(&root)?;
    assert!(
        !leftover.exists(),
        "an unfinished generation survived reopening"
    );
    let active = reopened.active()?.ok_or("nothing is active")?;
    assert!(active.number >= built.generation.number);
    assert!(active.library.is_file());
    reopened.activate(&active)?;
    Ok(())
}

#[test]
fn a_cancelled_build_publishes_nothing() -> Outcome {
    let good = generated()?;
    let root = repository().join("target/game-cancel");
    fs::remove_dir_all(&root).or_else(|error| match error.kind() {
        std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(error),
    })?;
    let store = Store::open(&root)?;
    let cancel = AtomicBool::new(true);
    cancel.store(true, Ordering::SeqCst);
    let outcome = store.build(&good, Profile::Debug, &cancel);
    assert!(
        matches!(outcome, Err(StoreError::Cargo(Failure::Cancelled))),
        "{outcome:?}"
    );
    assert_eq!(store.active()?, None);
    Ok(())
}
