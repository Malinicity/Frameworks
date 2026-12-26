//! Publication against a real folder, with single steps made to fail or race.

use super::*;
use rustix::io::Errno;
use std::cell::Cell;
use std::os::unix::fs::PermissionsExt as _;

fn refused(result: Result<Published, Failed>) -> Option<StoreError> {
    result.err().map(|failed| failed.error)
}

#[test]
fn publishes_loads_and_replaces_without_leftovers() -> Outcome {
    let scratch = Scratch::new()?;
    let path = scratch.file("Daño 漢字.fwdoc");
    let base = create(&path, "First")?;
    let loaded = load(&Disk, &path).map_err(Failure)?;
    assert_eq!(loaded.base, base);
    assert_eq!(*loaded.document, document("First"));
    let next = text("Second")?;
    let replaced = publish(&Disk, &path, next.as_bytes(), Expect::Matches(base));
    let clean = Published {
        base: Base::of(next.as_bytes()),
        warning: None,
    };
    assert_eq!(replaced, Ok(clean));
    assert_eq!(fs::read_to_string(&path)?, next);
    assert_eq!(scratch.entries()?, 1);
    Ok(())
}

#[test]
fn a_new_file_never_replaces_an_existing_one() -> Outcome {
    let scratch = Scratch::new()?;
    let path = scratch.file("taken.fwdoc");
    fs::write(&path, "someone else's file")?;
    let result = publish(&Disk, &path, b"mine", Expect::Absent);
    assert_eq!(refused(result), Some(StoreError::Exists));
    assert_eq!(fs::read_to_string(&path)?, "someone else's file");
    assert_eq!(scratch.entries()?, 1);
    Ok(())
}

#[test]
fn an_external_change_or_removal_is_a_conflict() -> Outcome {
    let scratch = Scratch::new()?;
    let path = scratch.file("shared.fwdoc");
    let base = create(&path, "First")?;
    let external = text("Other")?;
    fs::write(&path, &external)?;
    let mine = text("Mine")?;
    let result = publish(&Disk, &path, mine.as_bytes(), Expect::Matches(base));
    assert_eq!(refused(result), Some(StoreError::Changed));
    assert_eq!(fs::read_to_string(&path)?, external);
    fs::remove_file(&path)?;
    let result = publish(&Disk, &path, mine.as_bytes(), Expect::Matches(base));
    assert_eq!(refused(result), Some(StoreError::Changed));
    assert_eq!(scratch.entries()?, 0);
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Fault {
    StagingNameTaken,
    DiskFullWhileWriting,
    CorruptStaging,
    ReplaceFails,
    LinkUnsupported,
    ExchangeUnsupported,
    RemoveFails,
    TargetRedirected,
    UnreadableAfterwards,
    WriterDuringExchange,
    WriterAndNoWayBack,
}

/// The real disk with one step made to fail, or with one competing effect.
struct Faulty {
    fault: Fault,
    destination: PathBuf,
    exchanged: Cell<u32>,
}

impl Fs for Faulty {
    fn read(&self, path: &Path, limit: usize) -> io::Result<Vec<u8>> {
        let staged = path.extension().is_some_and(|value| value == "tmp");
        match self.fault {
            Fault::CorruptStaging if staged => Ok(Vec::from(b"torn")),
            Fault::UnreadableAfterwards if !staged && self.exchanged.get() > 0 => {
                Err(io::ErrorKind::PermissionDenied.into())
            }
            _ => Disk.read(path, limit),
        }
    }
    fn create(&self, path: &Path) -> io::Result<()> {
        if self.fault == Fault::StagingNameTaken {
            fs::write(path, "another program's file")?;
        }
        Disk.create(path)
    }
    fn fill(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if self.fault == Fault::DiskFullWhileWriting {
            Disk.fill(
                path,
                bytes.get(..bytes.len() / 2).map_or(bytes, |part| part),
            )?;
            return Err(io::ErrorKind::StorageFull.into());
        }
        Disk.fill(path, bytes)
    }
    fn resolve(&self, path: &Path) -> Result<PathBuf, StoreError> {
        if self.fault == Fault::TargetRedirected {
            return Ok(path.with_file_name("elsewhere.fwdoc"));
        }
        Disk.resolve(path)
    }
    fn link(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        if self.fault == Fault::LinkUnsupported {
            return Err(io::ErrorKind::Unsupported.into());
        }
        Disk.link(staged, destination)
    }
    fn exchange(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        let first = self.exchanged.get() == 0;
        match self.fault {
            Fault::ReplaceFails => return Err(io::ErrorKind::PermissionDenied.into()),
            Fault::ExchangeUnsupported => return Err(Errno::INVAL.into()),
            // Between validation and exchange another program writes.
            Fault::WriterDuringExchange | Fault::WriterAndNoWayBack if first => {
                fs::write(&self.destination, "raced")?;
            }
            Fault::WriterAndNoWayBack => return Err(io::ErrorKind::PermissionDenied.into()),
            _ => {}
        }
        Disk.exchange(staged, destination)?;
        self.exchanged.set(self.exchanged.get().saturating_add(1));
        Ok(())
    }
    fn replace(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        if self.fault == Fault::ReplaceFails {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Disk.replace(staged, destination)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        if self.fault == Fault::RemoveFails {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Disk.remove(path)
    }
}

struct Case {
    scratch: Scratch,
    path: PathBuf,
    base: Base,
    next: String,
}

impl Case {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let scratch = Scratch::new()?;
        let path = scratch.file("kept.fwdoc");
        let base = create(&path, "Original")?;
        Ok(Self {
            scratch,
            path,
            base,
            next: text("Replacement")?,
        })
    }

    fn publish(&self, fault: Fault, path: &Path, expect: Expect) -> Result<Published, Failed> {
        let files = Faulty {
            fault,
            destination: self.path.clone(),
            exchanged: Cell::new(0),
        };
        publish(&files, path, self.next.as_bytes(), expect)
    }
}

#[test]
fn every_failing_step_keeps_the_original_and_cleans_staging() -> Outcome {
    let cases = [
        (Fault::DiskFullWhileWriting, StoreError::DiskFull),
        (Fault::CorruptStaging, StoreError::Unverified),
        (Fault::ReplaceFails, StoreError::Denied),
        (Fault::TargetRedirected, StoreError::Moved),
    ];
    for (fault, expected) in cases {
        let case = Case::new()?;
        let result = case.publish(fault, &case.path, Expect::Matches(case.base));
        assert_eq!(
            result,
            Err(Failed {
                error: expected,
                staging_left: false
            })
        );
        assert_eq!(fs::read_to_string(&case.path)?, text("Original")?);
        assert_eq!(case.scratch.entries()?, 1);
    }
    Ok(())
}

#[test]
fn a_volume_without_hard_links_gets_no_placeholder() -> Outcome {
    let case = Case::new()?;
    let fresh = case.scratch.file("fresh.fwdoc");
    let result = case.publish(Fault::LinkUnsupported, &fresh, Expect::Absent);
    assert_eq!(refused(result), Some(StoreError::Unsupported));
    assert!(!fresh.exists());
    assert_eq!(case.scratch.entries()?, 1);
    Ok(())
}

#[test]
fn a_staging_name_owned_by_someone_else_is_never_removed() -> Outcome {
    let case = Case::new()?;
    let result = case.publish(
        Fault::StagingNameTaken,
        &case.path,
        Expect::Matches(case.base),
    );
    assert_eq!(refused(result), Some(StoreError::Exists));
    assert_eq!(case.scratch.entries()?, 2);
    assert_eq!(fs::read_to_string(&case.path)?, text("Original")?);
    Ok(())
}

#[test]
fn a_failure_after_the_commit_is_a_saved_file_with_a_warning() -> Outcome {
    let case = Case::new()?;
    let fresh = case.scratch.file("fresh.fwdoc");
    let linked = case.publish(Fault::RemoveFails, &fresh, Expect::Absent);
    assert_eq!(
        linked.map(|published| published.warning),
        Ok(Some(Warning::StagingLeft))
    );
    assert_eq!(fs::read_to_string(&fresh)?, case.next);
    let case = Case::new()?;
    let replaced = case.publish(
        Fault::UnreadableAfterwards,
        &case.path,
        Expect::Matches(case.base),
    );
    assert_eq!(
        replaced.map(|published| published.warning),
        Ok(Some(Warning::Unconfirmed))
    );
    assert_eq!(fs::read_to_string(&case.path)?, case.next);
    Ok(())
}

#[test]
fn a_failed_cleanup_is_reported_with_the_original_error() -> Outcome {
    let case = Case::new()?;
    let other = Base::of(b"something else");
    let result = case.publish(Fault::RemoveFails, &case.path, Expect::Matches(other));
    assert_eq!(
        result,
        Err(Failed {
            error: StoreError::Changed,
            staging_left: true
        })
    );
    Ok(())
}

#[test]
fn a_write_between_the_look_and_the_exchange_is_put_back() -> Outcome {
    let case = Case::new()?;
    let result = case.publish(
        Fault::WriterDuringExchange,
        &case.path,
        Expect::Matches(case.base),
    );
    assert_eq!(refused(result), Some(StoreError::Changed));
    assert_eq!(fs::read_to_string(&case.path)?, "raced");
    assert_eq!(case.scratch.entries()?, 1);
    Ok(())
}

#[test]
fn a_write_that_cannot_be_put_back_is_kept_and_said() -> Outcome {
    let case = Case::new()?;
    let result = case.publish(
        Fault::WriterAndNoWayBack,
        &case.path,
        Expect::Matches(case.base),
    );
    assert_eq!(
        result.map(|published| published.warning),
        Ok(Some(Warning::OtherKept))
    );
    assert_eq!(fs::read_to_string(&case.path)?, case.next);
    let mut kept = Vec::new();
    for entry in fs::read_dir(case.scratch.path())? {
        let path = entry?.path();
        if path != case.path {
            kept.push(fs::read_to_string(path)?);
        }
    }
    assert_eq!(kept, ["raced"]);
    Ok(())
}

#[test]
fn a_file_system_that_cannot_exchange_names_keeps_the_original() -> Outcome {
    let case = Case::new()?;
    let result = case.publish(
        Fault::ExchangeUnsupported,
        &case.path,
        Expect::Matches(case.base),
    );
    assert_eq!(refused(result), Some(StoreError::Unsupported));
    assert_eq!(fs::read_to_string(&case.path)?, text("Original")?);
    assert_eq!(case.scratch.entries()?, 1);
    Ok(())
}

fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[test]
fn an_unreadable_destination_is_reported_and_kept() -> Outcome {
    let case = Case::new()?;
    set_mode(&case.path, 0o200)?;
    let result = publish(
        &Disk,
        &case.path,
        case.next.as_bytes(),
        Expect::Matches(case.base),
    );
    let loaded = load(&Disk, &case.path);
    set_mode(&case.path, 0o644)?;
    assert_eq!(refused(result), Some(StoreError::Denied));
    assert!(matches!(loaded, Err(StoreError::Denied)));
    assert_eq!(fs::read_to_string(&case.path)?, text("Original")?);
    assert_eq!(case.scratch.entries()?, 1);
    Ok(())
}

#[test]
fn a_read_only_destination_is_reported_and_kept() -> Outcome {
    let case = Case::new()?;
    set_mode(&case.path, 0o444)?;
    let result = publish(
        &Disk,
        &case.path,
        case.next.as_bytes(),
        Expect::Matches(case.base),
    );
    let kept = fs::read_to_string(&case.path)?;
    set_mode(&case.path, 0o644)?;
    assert_eq!(refused(result), Some(StoreError::Denied));
    assert_eq!(kept, text("Original")?);
    assert_eq!(case.scratch.entries()?, 1);
    Ok(())
}

#[test]
fn a_replaced_file_keeps_its_permissions() -> Outcome {
    let case = Case::new()?;
    set_mode(&case.path, 0o640)?;
    let result = publish(
        &Disk,
        &case.path,
        case.next.as_bytes(),
        Expect::Matches(case.base),
    );
    assert_eq!(result.map(|published| published.warning), Ok(None));
    assert_eq!(
        fs::metadata(&case.path)?.permissions().mode() & 0o777,
        0o640
    );
    Ok(())
}

#[test]
fn an_observation_is_a_permission_for_that_content_only() -> Outcome {
    let case = Case::new()?;
    let seen = observe(&Disk, &case.path).map_err(Failure)?;
    assert_eq!(seen, Expect::Matches(case.base));
    fs::write(&case.path, "changed while the question was on screen")?;
    let result = publish(&Disk, &case.path, case.next.as_bytes(), seen);
    assert_eq!(refused(result), Some(StoreError::Changed));
    fs::remove_file(&case.path)?;
    assert_eq!(observe(&Disk, &case.path), Ok(Expect::Absent));
    Ok(())
}

#[test]
fn hard_links_are_the_same_file_and_copies_are_not() -> Outcome {
    let case = Case::new()?;
    let link = case.scratch.file("link.fwdoc");
    fs::hard_link(&case.path, &link)?;
    let copy = case.scratch.file("copy.fwdoc");
    fs::copy(&case.path, &copy)?;
    assert_eq!(compare_files(&case.path, &link), Alias::Same);
    assert_eq!(compare_files(&case.path, &copy), Alias::Distinct);
    let absent = case.scratch.file("absent.fwdoc");
    assert_eq!(compare_files(&case.path, &absent), Alias::Distinct);
    Ok(())
}

#[test]
fn a_link_that_cannot_be_probed_is_unknown_rather_than_distinct() -> Outcome {
    let case = Case::new()?;
    let closed = case.scratch.file("closed");
    fs::create_dir(&closed)?;
    let link = closed.join("link.fwdoc");
    fs::hard_link(&case.path, &link)?;
    set_mode(&closed, 0o000)?;
    let unseen = compare_files(&case.path, &link);
    set_mode(&closed, 0o755)?;
    assert_eq!(unseen, Alias::Unknown);
    assert_eq!(compare_files(&case.path, &link), Alias::Same);
    Ok(())
}
