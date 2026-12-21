use super::fixture::{ATTACK, DEFENSE, HEALTH, Outcome, driver, set_base};
use gas_core::attributes::{AttributeError, WriteJournal};

#[test]
fn rollback_restores_only_own_writes() -> Outcome {
    let mut held = driver()?;
    let mut journal = WriteJournal::with_capacity(4);
    for (id, value) in [(HEALTH, 70.0), (ATTACK, 12.0), (HEALTH, 60.0)] {
        let write = held.stage_base_write(id, value)?;
        journal.commit_write(&mut held, &write);
    }
    assert!(journal.is_valid() && journal.owns_committed_writes(&held));
    set_base(&mut held, ATTACK, 30.0)?;
    assert!(!journal.owns_committed_writes(&held));
    assert!(
        !journal.compensate(&mut held, |_, _| {}),
        "one write was not ours to undo"
    );
    assert_eq!(
        (held.base(HEALTH), held.base(ATTACK)),
        (Some(100.0), Some(30.0))
    );
    assert_eq!(held.current(HEALTH), Some(100.0));
    assert!(!journal.compensate(&mut held, |_, _| {}), "settled once");
    Ok(())
}

#[test]
fn a_foreign_write_between_two_of_ours_spoils_the_journal() -> Outcome {
    let mut held = driver()?;
    let mut journal = WriteJournal::with_capacity(4);
    let write = held.stage_base_write(HEALTH, 70.0)?;
    journal.commit_write(&mut held, &write);
    set_base(&mut held, HEALTH, 40.0)?;
    let write = held.stage_base_write(HEALTH, 30.0)?;
    journal.commit_write(&mut held, &write);
    assert!(!journal.is_valid());
    assert!(!journal.compensate(&mut held, |_, _| {}));
    assert_eq!(
        held.base(HEALTH),
        Some(40.0),
        "nothing more was written or undone"
    );
    journal.reset();
    assert!(journal.is_valid(), "a reset journal starts over");
    Ok(())
}

#[test]
fn a_receipt_restores_what_is_still_as_predicted() -> Outcome {
    let mut held = driver()?;
    set_base(&mut held, HEALTH, 5.0)?;
    let Some(before) = held.receipt(HEALTH) else {
        return Err(AttributeError::NotFound);
    };
    set_base(&mut held, HEALTH, 0.0)?;
    assert!(held.restore_if_unchanged(&before, 0.0, |_, _| {}));
    assert_eq!(held.base(HEALTH), Some(5.0));
    assert!(
        !held.restore_if_unchanged(&before, 0.0, |_, _| {}),
        "the value moved on"
    );
    set_base(&mut held, HEALTH, 60.0)?;
    assert!(!held.restore_if_unchanged(&before, 0.0, |_, _| {}));
    assert_eq!(held.base(HEALTH), Some(60.0));
    Ok(())
}

#[test]
fn a_staged_batch_commits_whole_or_not_at_all() -> Outcome {
    let mut held = driver()?;
    let first = held.stage_base_write(HEALTH, 25.0)?;
    let second = held.stage_base_write(ATTACK, 11.0)?;
    set_base(&mut held, ATTACK, 12.0)?;
    set_base(&mut held, ATTACK, 10.0)?;
    assert!(
        !held.commit_batch(&[first, second]),
        "the value came back, not the write"
    );
    assert_eq!(
        (held.base(HEALTH), held.base(ATTACK)),
        (Some(100.0), Some(10.0))
    );
    assert_eq!(held.commit_base_write(&second), Err(AttributeError::Stale));
    let bad = held.stage_base_write(DEFENSE, f64::INFINITY)?;
    assert!(!held.commit_batch(&[first, bad]));
    assert_eq!(held.commit_base_write(&bad), Err(AttributeError::NonFinite));
    assert!(
        !held.commit_batch(&[first, first]),
        "one write per attribute"
    );
    assert_eq!(held.base(HEALTH), Some(100.0));
    let second = held.stage_base_write(ATTACK, 12.0)?;
    assert!(held.commit_batch(&[first, second]));
    assert_eq!(
        (held.base(HEALTH), held.base(ATTACK)),
        (Some(25.0), Some(12.0))
    );
    Ok(())
}
