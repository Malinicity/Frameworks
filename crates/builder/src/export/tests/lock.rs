//! The one writer of an export folder: only a lock this program knows is its
//! own to take and to remove.

use super::{BEFORE, EXE, Outcome, exported, folder, held, plain, read, recover};
use std::cell::Cell;
use std::fs;
use std::path::Path;

const LOCK: &str = "lock.frameworks-export";
const PROOF: &[u8] = b"Frameworks export lock 1\n";

/// Neither a recovery nor an export takes what is at the name of the lock.
fn refused(target: &Path) -> Outcome {
    let before = held(target)?;
    let recovered = recover(target);
    assert!(
        matches!(&recovered, Err(error)
            if error.to_string().contains("Not a Frameworks export lock")),
        "{recovered:?}"
    );
    assert!(exported(target, false, &BEFORE, &plain).is_err());
    assert_eq!(held(target)?, before);
    Ok(())
}

#[test]
fn an_unrecognized_export_lock_is_never_taken_or_removed() -> Outcome {
    let longer = [PROOF, b"mine"].concat();
    // Notes, nothing, part of the signature and more than the signature.
    let cases = [b"my private notes".as_slice(), b"", b"Frameworks", &longer];
    for (at, bytes) in cases.into_iter().enumerate() {
        let target = folder(&["foreign-lock-", &at.to_string()].concat())?;
        let lock = target.join(LOCK);
        fs::write(&lock, bytes)?;
        fs::write(target.join("notes.txt"), "untouched")?;
        refused(&target)?;
        assert_eq!(fs::read(&lock)?, bytes);
    }
    Ok(())
}

#[test]
fn a_folder_at_the_name_of_the_export_lock_is_left_as_it_is() -> Outcome {
    let target = folder("folder-lock")?;
    let lock = target.join(LOCK);
    fs::create_dir(&lock)?;
    fs::write(lock.join("mine"), "x")?;
    let before = held(&target)?;
    assert!(recover(&target).is_err());
    assert!(exported(&target, false, &BEFORE, &plain).is_err());
    assert_eq!(held(&target)?, before);
    assert_eq!(fs::read(lock.join("mine"))?, b"x");
    Ok(())
}

#[test]
fn a_recognized_abandoned_export_lock_can_be_taken_again() -> Outcome {
    let target = folder("abandoned-owned-lock")?;
    let lock = target.join(LOCK);
    fs::write(&lock, PROOF)?;
    recover(&target)?;
    assert!(!lock.exists());
    exported(&target, false, &BEFORE, &plain)?;
    assert_eq!(read(&target, EXE).as_deref(), Some("one"));
    assert!(!lock.exists());
    Ok(())
}

/// What another puts at the name while the export holds its own file is not
/// removed when the export ends.
#[test]
fn a_file_that_took_the_name_of_a_held_lock_stays() -> Outcome {
    let target = folder("replaced-lock")?;
    let (lock, aside) = (target.join(LOCK), target.join("aside"));
    let done = Cell::new(false);
    exported(&target, false, &BEFORE, &|_| {
        if !done.replace(true) {
            fs::rename(&lock, &aside)?;
            fs::write(&lock, "theirs")?;
        }
        Ok(())
    })?;
    assert!(done.get());
    assert_eq!(fs::read(&lock)?, b"theirs");
    assert_eq!(fs::read(&aside)?, PROOF);
    Ok(())
}
