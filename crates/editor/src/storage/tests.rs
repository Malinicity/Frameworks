use super::draft::{self, Draft, Origin};
use super::*;
use std::fs;
use std::io;
use visual::document::{DocumentId, GraphId, NamedGraph, Problem, encode};
use visual::graph::GraphData;

/// An isolated folder that removes only itself.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new() -> io::Result<Self> {
        let mut name = String::from("frameworks-test-");
        name.push_str(&nonce().to_string());
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path)?;
        Ok(Self(fs::canonicalize(path)?))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn entries(&self) -> io::Result<usize> {
        Ok(fs::read_dir(&self.0)?.count())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        match fs::remove_dir_all(&self.0) {
            Ok(()) => {}
            // A leftover temporary folder does not invalidate the test.
            Err(_leftover) => {}
        }
    }
}

type Outcome = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug)]
struct Failure(StoreError);

impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0.message())
    }
}

impl std::error::Error for Failure {}

fn document(name: &str) -> DocumentData {
    DocumentData {
        id: DocumentId::new(42),
        graphs: Vec::from([NamedGraph {
            id: GraphId::new(0),
            name: name.into(),
            data: GraphData::default(),
        }]),
    }
}

fn text(name: &str) -> Result<String, Failure> {
    encode(&document(name)).map_err(|error| Failure(StoreError::Format(error)))
}

fn create(path: &Path, name: &str) -> Result<Base, Failure> {
    publish(&Disk, path, text(name)?.as_bytes(), Expect::Absent).map_err(Failure)
}

#[test]
fn publishes_loads_and_replaces_without_leftovers() -> Outcome {
    let scratch = Scratch::new()?;
    let path = scratch.file("Daño 漢字.fwdoc");
    let base = create(&path, "First")?;
    let loaded = load(&Disk, &path).map_err(Failure)?;
    assert_eq!(loaded.base, base);
    assert_eq!(loaded.document, document("First"));
    let next = text("Second")?;
    let replaced =
        publish(&Disk, &path, next.as_bytes(), Expect::Matches(base)).map_err(Failure)?;
    assert_eq!(replaced, Base::of(next.as_bytes()));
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
    assert_eq!(result, Err(StoreError::Exists));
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
    assert_eq!(result, Err(StoreError::Changed));
    assert_eq!(fs::read_to_string(&path)?, external);
    fs::remove_file(&path)?;
    let result = publish(&Disk, &path, mine.as_bytes(), Expect::Matches(base));
    assert_eq!(result, Err(StoreError::Changed));
    assert_eq!(scratch.entries()?, 0);
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Fault {
    DiskFullWhileWriting,
    SyncFails,
    CorruptStaging,
    ReplaceFails,
}

/// The real disk with one step made to fail.
struct Faulty(Fault);

impl Fs for Faulty {
    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let bytes = Disk.read(path)?;
        let staged = path.extension().is_some_and(|value| value == "tmp");
        if self.0 == Fault::CorruptStaging && staged {
            return Ok(Vec::from(b"torn"));
        }
        Ok(bytes)
    }
    fn stage(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        match self.0 {
            Fault::DiskFullWhileWriting => {
                Disk.stage(
                    path,
                    bytes.get(..bytes.len() / 2).map_or(bytes, |part| part),
                )?;
                Err(io::ErrorKind::StorageFull.into())
            }
            Fault::SyncFails => {
                Disk.stage(path, bytes)?;
                Err(io::Error::other("sync"))
            }
            _ => Disk.stage(path, bytes),
        }
    }
    fn publish_new(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        Disk.publish_new(staged, destination)
    }
    fn publish_over(&self, staged: &Path, destination: &Path) -> io::Result<()> {
        if self.0 == Fault::ReplaceFails {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Disk.publish_over(staged, destination)
    }
    fn remove(&self, path: &Path) -> io::Result<()> {
        Disk.remove(path)
    }
}

#[test]
fn every_failing_step_keeps_the_original_and_cleans_staging() -> Outcome {
    let cases = [
        (Fault::DiskFullWhileWriting, StoreError::DiskFull),
        (Fault::SyncFails, StoreError::Io),
        (Fault::CorruptStaging, StoreError::Unverified),
        (Fault::ReplaceFails, StoreError::Denied),
    ];
    for (fault, expected) in cases {
        let scratch = Scratch::new()?;
        let path = scratch.file("kept.fwdoc");
        let base = create(&path, "Original")?;
        let next = text("Replacement")?;
        let result = publish(
            &Faulty(fault),
            &path,
            next.as_bytes(),
            Expect::Matches(base),
        );
        assert_eq!(result, Err(expected));
        assert_eq!(fs::read_to_string(&path)?, text("Original")?);
        assert_eq!(scratch.entries()?, 1);
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_destination_locked_by_windows_is_reported_and_kept() -> Outcome {
    use std::os::windows::fs::OpenOptionsExt as _;
    let scratch = Scratch::new()?;
    let path = scratch.file("locked.fwdoc");
    create(&path, "Original")?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&path)?;
    let next = text("Replacement")?;
    let result = publish(&Disk, &path, next.as_bytes(), Expect::Any);
    assert!(matches!(result, Err(StoreError::Busy | StoreError::Denied)));
    assert!(matches!(load(&Disk, &path), Err(StoreError::Busy)));
    drop(lock);
    assert_eq!(fs::read_to_string(&path)?, text("Original")?);
    assert_eq!(scratch.entries()?, 1);
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_read_only_destination_is_reported_and_kept() -> Outcome {
    let scratch = Scratch::new()?;
    let path = scratch.file("protected.fwdoc");
    let base = create(&path, "Original")?;
    let mut permissions = fs::metadata(&path)?.permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions.clone())?;
    let next = text("Replacement")?;
    let result = publish(&Disk, &path, next.as_bytes(), Expect::Matches(base));
    let kept = fs::read_to_string(&path)?;
    #[expect(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&path, permissions)?;
    assert_eq!(result, Err(StoreError::Denied));
    assert_eq!(kept, text("Original")?);
    Ok(())
}

#[test]
fn a_staging_file_left_by_a_crash_does_not_affect_the_document() -> Outcome {
    let scratch = Scratch::new()?;
    let path = scratch.file("crash.fwdoc");
    let base = create(&path, "Original")?;
    fs::write(
        scratch.file(".crash.fwdoc.1.tmp"),
        "frameworks-document 1\ncat",
    )?;
    assert_eq!(load(&Disk, &path).map_err(Failure)?.base, base);
    Ok(())
}

#[test]
fn rejected_files_are_left_byte_for_byte() -> Outcome {
    let scratch = Scratch::new()?;
    let path = scratch.file("future.fwdoc");
    let future = text("Kept")?.replacen("frameworks-document 1", "frameworks-document 9", 1);
    fs::write(&path, &future)?;
    let result = load(&Disk, &path).map(|loaded| loaded.base);
    assert!(matches!(
        result,
        Err(StoreError::Format(error)) if error.problem == Problem::NewerSchema
    ));
    assert_eq!(fs::read_to_string(&path)?, future);
    fs::write(&path, [0xff, 0xfe, 0x00])?;
    assert!(matches!(load(&Disk, &path), Err(StoreError::NotText)));
    assert!(matches!(
        load(&Disk, &scratch.file("absent.fwdoc")),
        Err(StoreError::NotFound)
    ));
    Ok(())
}

#[test]
fn aliases_of_one_file_resolve_to_one_path() -> Outcome {
    let scratch = Scratch::new()?;
    let path = scratch.file("Alias.fwdoc");
    create(&path, "One")?;
    fs::create_dir(scratch.file("sub"))?;
    let dotted = scratch.file("sub").join("..").join("Alias.fwdoc");
    let resolved = resolve(&path).map_err(Failure)?;
    assert_eq!(resolve(&dotted).map_err(Failure)?, resolved);
    if cfg!(windows) {
        assert_eq!(
            resolve(&scratch.file("aLiAs.FWDOC")).map_err(Failure)?,
            resolved
        );
    }
    Ok(())
}

#[test]
fn long_paths_roundtrip() -> Outcome {
    let scratch = Scratch::new()?;
    let folder = scratch.file(&"deep".repeat(40)).join("nested".repeat(30));
    fs::create_dir_all(&folder)?;
    let path = folder.join("document.fwdoc");
    assert!(path.as_os_str().len() > 260);
    create(&path, "Deep")?;
    assert_eq!(
        load(&Disk, &path).map_err(Failure)?.document,
        document("Deep")
    );
    Ok(())
}

#[test]
fn drafts_roundtrip_repeatedly_and_detect_damage() -> Outcome {
    let scratch = Scratch::new()?;
    let folder = scratch.file("recovery");
    assert!(draft::scan(&folder).map_err(Failure)?.is_empty());
    let file = folder.join(draft::file_name(1, DocumentId::new(42), 7));
    let saved = Draft {
        origin: Some(Origin {
            path: scratch.file("source.fwdoc"),
            base: Base::of(b"previous"),
        }),
        document: document("Unsaved"),
    };
    draft::write(&file, &saved).map_err(Failure)?;
    draft::write(&file, &saved).map_err(Failure)?;
    for _ in 0..2 {
        let found = draft::scan(&folder).map_err(Failure)?;
        assert_eq!(found.len(), 1);
        assert_eq!(
            found.first().map(|entry| entry.draft.clone()),
            Some(Ok(saved.clone()))
        );
    }
    let untitled = Draft {
        origin: None,
        document: document("New"),
    };
    draft::write(&file, &untitled).map_err(Failure)?;
    assert_eq!(draft::read(&file), Ok(untitled));
    let damaged = fs::read_to_string(&file)?.replacen("New", "Nex", 1);
    fs::write(&file, damaged)?;
    assert_eq!(draft::read(&file), Err(StoreError::Damaged));
    draft::remove(&file).map_err(Failure)?;
    draft::remove(&file).map_err(Failure)?;
    assert!(draft::scan(&folder).map_err(Failure)?.is_empty());
    Ok(())
}
