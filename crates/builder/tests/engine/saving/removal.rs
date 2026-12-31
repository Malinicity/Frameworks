//! A save that is deleted: it goes with everything kept for it, a cut in the
//! middle never gives it back, and what a save refuses is refused.

use super::{Held, MOST, fresh, one, save_files, save_removal, saved, value};
use save_files::{PREVIOUS, PRIVATE, publish};
use save_removal::{removed, settle};
use std::fs;
use std::io;
use std::path::Path;

/// What a removal cut off right after its commit leaves.
const DELETING: &[u8] = b"Frameworks save 2 delete\n";

/// Two saves of `one`, so it has a previous one, after what an earlier build left.
fn twice(root: &Path) -> io::Result<Held> {
    fs::write(root.join("one.bak"), b"earlier build")?;
    let (target, held) = one(root)?;
    publish(&target, &held, b"A", MOST, false)?;
    publish(&target, &held, b"B", MOST, true)?;
    Ok((target, held))
}

#[test]
fn a_deleted_save_never_comes_back() -> io::Result<()> {
    let root = fresh("deleted")?;
    let (target, held) = twice(&root)?;
    let dir = held.dir.clone();
    drop(held);
    assert!(removed(&root, &["one"])?);
    let (_, held) = one(&root)?;
    assert_eq!(value(&target, &held)?, None);
    drop(held);
    for gone in [target.clone(), root.join("one.bak"), dir.join(PREVIOUS)] {
        assert!(!gone.exists(), "{gone:?}");
    }
    assert!(!dir.join("save-intent").exists());
    assert!(!removed(&root, &["one"])?);
    // Nothing is made for a save that was never there.
    assert!(!removed(&root, &["none", "one"])?);
    assert!(!removed(&root, &["ghost"])?);
    assert!(!root.join("none").exists());
    assert!(!root.join(PRIVATE).join("ghost").exists());
    // A save of its own is not taken as the old copy of another.
    for name in ["two.bak", "two"] {
        let gone = || io::Error::from(io::ErrorKind::NotFound);
        let (parent, target) = save_files::located(&root, &[name], true)?.ok_or_else(gone)?;
        let held = save_files::slot(&parent, &target, true)?.ok_or_else(gone)?;
        publish(&target, &held, name.as_bytes(), MOST, false)?;
    }
    assert!(removed(&root, &["two"])?);
    assert_eq!(fs::read(root.join("two.bak"))?, b"two.bak");
    assert!(!root.join("two").exists());
    Ok(())
}

#[test]
fn a_removal_cut_off_reads_as_gone_and_is_finished() -> io::Result<()> {
    let root = fresh("removal-cut")?;
    let (target, held) = twice(&root)?;
    // Cut right after the commit: every file is still there.
    fs::write(held.dir.join("save-intent"), DELETING)?;
    assert_eq!(value(&target, &held)?, None);
    // Reading changes nothing.
    assert!(target.exists() && held.dir.join(PREVIOUS).exists());
    // The next writer finishes it before its own.
    settle(&target, &held)?;
    assert!(!target.exists() && !held.dir.join(PREVIOUS).exists());
    assert!(!root.join("one.bak").exists());
    publish(&target, &held, b"C", MOST, false)?;
    assert_eq!(value(&target, &held)?, saved(b"C"));
    // Cut with the current value gone and the previous one still there.
    publish(&target, &held, b"D", MOST, true)?;
    fs::write(held.dir.join("save-intent"), DELETING)?;
    fs::remove_file(&target)?;
    assert_eq!(value(&target, &held)?, None);
    drop(held);
    assert!(!removed(&root, &["one"])?);
    let (_, held) = one(&root)?;
    assert!(!held.dir.join(PREVIOUS).exists());
    assert!(!held.dir.join("save-intent").exists());
    // A save that goes on without settling first finishes it too.
    publish(&target, &held, b"E", MOST, false)?;
    fs::write(held.dir.join("save-intent"), DELETING)?;
    publish(&target, &held, b"F", MOST, false)?;
    assert_eq!(value(&target, &held)?, saved(b"F"));
    Ok(())
}

#[test]
fn a_removal_is_refused_by_the_same_guards_as_a_save() -> io::Result<()> {
    let root = fresh("removal-refused")?;
    fs::create_dir(root.join("folder"))?;
    assert!(removed(&root, &["folder"]).is_err());
    assert!(root.join("folder").is_dir());
    let (target, held) = twice(&root)?;
    let dir = held.dir.clone();
    // Another writer has it.
    assert!(removed(&root, &["one"]).is_err());
    drop(held);
    for name in ["save-intent", "published"] {
        let before = fs::read(dir.join(name)).ok();
        fs::write(dir.join(name), b"mine")?;
        assert!(removed(&root, &["one"]).is_err(), "{name}");
        assert_eq!(fs::read(dir.join(name))?, b"mine");
        match before {
            Some(bytes) => fs::write(dir.join(name), bytes)?,
            None => fs::remove_file(dir.join(name))?,
        }
    }
    assert_eq!(fs::read(&target)?, b"B");
    assert_eq!(fs::read(dir.join(PREVIOUS))?, b"A");
    #[cfg(windows)]
    {
        use super::kept_open;
        // The value cannot go: nothing went, and it is as it was.
        let open = kept_open(&target)?;
        assert!(removed(&root, &["one"]).is_err());
        drop(open);
        assert!(!dir.join("save-intent").exists());
        assert_eq!(fs::read(&target)?, b"B");
        assert_eq!(fs::read(dir.join(PREVIOUS))?, b"A");
        // A later one cannot: it reads as gone, and the next removal finishes.
        let open = kept_open(&dir.join(PREVIOUS))?;
        let said = removed(&root, &["one"]).err().map(|held| held.to_string());
        assert!(
            said.as_ref().is_some_and(|said| said.contains("pending")),
            "{said:?}"
        );
        drop(open);
        let (_, held) = one(&root)?;
        assert_eq!(value(&target, &held)?, None);
        drop(held);
        removed(&root, &["one"])?;
        assert!(!dir.join(PREVIOUS).exists());
        assert!(!dir.join("save-intent").exists());
    }
    Ok(())
}
