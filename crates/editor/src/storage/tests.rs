mod journal;
mod publication;
pub(crate) mod recovery;

use super::draft::{self, Draft, Origin};
use super::*;
use std::fs;
use std::io;
use visual::document::{DocumentId, GraphId, NamedGraph, Problem, SCHEMA_VERSION, encode};
use visual::graph::GraphData;

/// An isolated folder that removes only itself.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub(crate) fn new() -> io::Result<Self> {
        let mut scratch = Self::named("test")?;
        scratch.0 = fs::canonicalize(&scratch.0)?;
        Ok(scratch)
    }

    /// The same, with `label` in its name and its path as the system gives it.
    pub(crate) fn named(label: &str) -> io::Result<Self> {
        let name = ["frameworks-", label, "-", &nonce().to_string()].concat();
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path)?;
        Ok(Self(path))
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

/// A stand-in for the engine: a program compiled into `folder` whose `main`
/// is `body`.
pub(crate) fn fake_engine(folder: &Path, body: &str) -> io::Result<PathBuf> {
    let source = folder.join("engine.rs");
    let program = folder.join("engine");
    fs::write(&source, ["fn main() {\n", body, "\n}\n"].concat())?;
    let built = std::process::Command::new("rustc")
        .args(["--edition=2024", "-o"])
        .arg(&program)
        .arg(&source)
        .output()?;
    if built.status.success() {
        Ok(program)
    } else {
        let said = String::from_utf8_lossy(&built.stderr).into_owned();
        Err(io::Error::other(said))
    }
}

#[derive(Debug)]
pub(crate) struct Failure(StoreError);

impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0.message())
    }
}

impl std::error::Error for Failure {}

fn document(name: &str) -> DocumentData {
    DocumentData::new(
        DocumentId::new(42),
        Vec::from([NamedGraph {
            id: GraphId::new(0),
            name: name.into(),
            data: GraphData::default(),
        }]),
    )
}

pub(crate) fn text(name: &str) -> Result<String, Failure> {
    encode(&document(name)).map_err(|error| Failure(StoreError::Format(error)))
}

fn create(path: &Path, name: &str) -> Result<Base, Failure> {
    publish(&Disk, path, text(name)?.as_bytes(), Expect::Absent)
        .map(|published| published.base)
        .map_err(|failed| Failure(failed.error))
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
    let newer = ["frameworks-document ", &(SCHEMA_VERSION + 1).to_string()].concat();
    let future = text("Kept")?.replacen("frameworks-document 1", &newer, 1);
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
    // Linux keeps the case of names: another spelling is another file.
    assert_ne!(
        resolve(&scratch.file("aLiAs.FWDOC")).map_err(Failure)?,
        resolved
    );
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
        *load(&Disk, &path).map_err(Failure)?.document,
        document("Deep")
    );
    Ok(())
}

#[test]
fn drafts_roundtrip_repeatedly_and_detect_damage() -> Outcome {
    let scratch = Scratch::new()?;
    let folder = scratch.file("recovery");
    assert!(draft::scan(&folder).map_err(Failure)?.found.is_empty());
    let file = folder.join(draft::file_name(1, DocumentId::new(42), 7));
    let saved = unsaved("Unsaved", &scratch);
    draft::write(&file, &saved).map_err(Failure)?;
    draft::write(&file, &saved).map_err(Failure)?;
    for _ in 0..2 {
        let found = draft::scan(&folder).map_err(Failure)?.found;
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
    assert!(draft::scan(&folder).map_err(Failure)?.found.is_empty());
    Ok(())
}

fn unsaved(name: &str, scratch: &Scratch) -> Draft {
    Draft {
        origin: Some(Origin {
            path: scratch.file("source.fwdoc"),
            base: Base::of(b"previous"),
        }),
        document: document(name),
    }
}

fn offered(scratch: &Scratch) -> Result<draft::Found, Box<dyn std::error::Error>> {
    let folder = scratch.file("recovery");
    let file = folder.join(draft::file_name(1, DocumentId::new(42), 7));
    draft::write(&file, &unsaved("Offered", scratch)).map_err(Failure)?;
    let mut found = draft::scan(&folder).map_err(Failure)?.found;
    Ok(found.pop().ok_or(Failure(StoreError::NotFound))?)
}

#[test]
fn only_one_of_two_claimants_gets_an_abandoned_draft() -> Outcome {
    let scratch = Scratch::new()?;
    let found = offered(&scratch)?;
    let first = scratch.file("recovery").join("2-42-1.fwdraft");
    let second = scratch.file("recovery").join("3-42-1.fwdraft");
    assert_eq!(draft::claim(&found, &first), Ok(()));
    assert_eq!(draft::claim(&found, &second), Err(StoreError::NotFound));
    assert!(first.exists() && !second.exists() && !found.file.exists());
    Ok(())
}

#[test]
fn a_draft_that_changed_since_it_was_offered_is_not_claimed() -> Outcome {
    let scratch = Scratch::new()?;
    let found = offered(&scratch)?;
    let newer = unsaved("Newer", &scratch);
    draft::write(&found.file, &newer).map_err(Failure)?;
    let mine = scratch.file("recovery").join("2-42-1.fwdraft");
    assert_eq!(draft::claim(&found, &mine), Err(StoreError::Changed));
    assert!(!mine.exists());
    assert_eq!(draft::read(&found.file), Ok(newer));
    Ok(())
}

#[test]
fn a_returned_claim_never_replaces_a_newer_file() -> Outcome {
    let scratch = Scratch::new()?;
    let found = offered(&scratch)?;
    let mine = scratch.file("recovery").join("2-42-1.fwdraft");
    draft::claim(&found, &mine).map_err(Failure)?;
    fs::write(&found.file, "newcomer")?;
    assert_eq!(
        draft::give_back(&mine, &found.file),
        Err(StoreError::Exists)
    );
    assert_eq!(fs::read_to_string(&found.file)?, "newcomer");
    assert!(mine.exists());
    Ok(())
}

#[test]
fn a_scan_states_how_many_drafts_it_left_out() -> Outcome {
    let scratch = Scratch::new()?;
    let folder = scratch.file("recovery");
    fs::create_dir(&folder)?;
    for session in 0..67 {
        fs::write(
            folder.join(draft::file_name(1, DocumentId::new(42), session)),
            "damaged",
        )?;
    }
    let scan = draft::scan(&folder).map_err(Failure)?;
    assert_eq!((scan.found.len(), scan.more, scan.unreadable), (64, 3, 0));
    Ok(())
}

/// One lock that cannot be used says nothing about the other drafts.
#[test]
fn a_lock_that_cannot_be_used_does_not_hide_the_other_drafts() -> Outcome {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode));
    let scratch = Scratch::new()?;
    let folder = scratch.file("recovery");
    fs::create_dir(&folder)?;
    for owner in [1, 2] {
        fs::write(
            folder.join(draft::file_name(owner, DocumentId::new(42), 7)),
            "work",
        )?;
    }
    fs::write(folder.join("1.lock"), "")?;
    // It cannot be opened, so whether its owner runs cannot be told.
    mode(&folder.join("1.lock"), 0o000)?;
    let scan = draft::scan(&folder).map_err(Failure)?;
    assert_eq!((scan.found.len(), scan.unreadable), (1, 1));
    mode(&folder.join("1.lock"), 0o644)?;
    // It can be read and not removed: it is stale and stays for later.
    mode(&folder, 0o555)?;
    let scan = draft::scan(&folder);
    mode(&folder, 0o755)?;
    let scan = scan.map_err(Failure)?;
    assert_eq!((scan.found.len(), scan.unreadable), (2, 0));
    assert!(folder.join("1.lock").exists());
    Ok(())
}

fn damaged(scratch: &Scratch, content: &str) -> Result<draft::Found, Box<dyn std::error::Error>> {
    let folder = scratch.file("recovery");
    fs::create_dir_all(&folder)?;
    let file = folder.join(draft::file_name(1, DocumentId::new(0), 7));
    fs::write(&file, content)?;
    let mut found = draft::scan(&folder).map_err(Failure)?.found;
    found
        .pop()
        .ok_or_else(|| Box::new(Failure(StoreError::NotFound)) as Box<dyn std::error::Error>)
}

#[test]
fn a_damaged_draft_replaced_by_another_damaged_draft_is_not_taken() -> Outcome {
    let scratch = Scratch::new()?;
    let found = damaged(&scratch, "first unreadable work")?;
    assert_eq!(found.draft, Err(StoreError::Damaged));
    fs::write(&found.file, "second unreadable work")?;
    let mine = scratch.file("mine.fwdraft");
    assert_eq!(draft::claim(&found, &mine), Err(StoreError::Changed));
    assert_eq!(fs::read_to_string(&found.file)?, "second unreadable work");
    assert!(!mine.exists());
    Ok(())
}

#[test]
fn an_unchanged_damaged_draft_can_be_taken_for_discarding() -> Outcome {
    let scratch = Scratch::new()?;
    let found = damaged(&scratch, "unreadable work")?;
    let mine = scratch.file("mine.fwdraft");
    assert_eq!(draft::claim(&found, &mine), Ok(()));
    assert!(mine.exists() && !found.file.exists());
    Ok(())
}

#[test]
fn a_draft_whose_bytes_were_never_read_authorizes_nothing() -> Outcome {
    let scratch = Scratch::new()?;
    let mut found = damaged(&scratch, "unreadable work")?;
    found.observed = Err(StoreError::Busy);
    let mine = scratch.file("mine.fwdraft");
    assert_eq!(draft::claim(&found, &mine), Err(StoreError::Busy));
    assert_eq!(fs::read_to_string(&found.file)?, "unreadable work");
    Ok(())
}

#[test]
fn a_failed_claim_leaves_both_names_as_they_were() -> Outcome {
    let scratch = Scratch::new()?;
    let found = damaged(&scratch, "unreadable work")?;
    let mine = scratch.file("mine.fwdraft");
    fs::write(&mine, "already here")?;
    assert_eq!(draft::claim(&found, &mine), Err(StoreError::Exists));
    assert_eq!(fs::read_to_string(&mine)?, "already here");
    assert_eq!(fs::read_to_string(&found.file)?, "unreadable work");
    Ok(())
}
