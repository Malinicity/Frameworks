use super::{Cause, Decision, Interrupted, Records, Refusal, Request, resolve};
use crate::storage::manifest::{Irregular, Problem};
use crate::storage::resource_tools::{Batch, Step, apply};
use crate::storage::tests::Scratch;
use crate::storage::{StoreError, resolve as real};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;
use visual::document::{DocumentData, DocumentId, GraphId, NamedGraph, encode};
use visual::graph::GraphData;

type Outcome = Result<(), Box<dyn std::error::Error>>;
/// Every entry under a folder, with what a file holds and when it was written.
type Held = BTreeMap<PathBuf, Option<(Vec<u8>, SystemTime)>>;

const BARE: &str = "frameworks-project 1\n";
const ENTRY: &str = "frameworks-project 1\nentry graphs/main.fwdoc\n";
const SETTINGS: &str = "config_version=5\n\n[application]\n\nconfig/name=\"Game\"\n";

fn document() -> Result<String, Box<dyn std::error::Error>> {
    let graph = NamedGraph {
        id: GraphId::new(0),
        name: "Main".into(),
        data: GraphData::default(),
    };
    let data = DocumentData::new(DocumentId::new(7), Vec::from([graph]));
    encode(&data).map_err(|_| "the sample document was refused".into())
}

/// A folder holding `files`, each with its text.
fn folder(files: &[(&str, &str)]) -> Result<Scratch, Box<dyn std::error::Error>> {
    let scratch = Scratch::new()?;
    for (name, text) in files {
        let path = scratch.file(name);
        fs::create_dir_all(path.parent().ok_or("no folder")?)?;
        fs::write(path, text)?;
    }
    Ok(scratch)
}

fn held(root: &Path) -> io::Result<Held> {
    let mut found = BTreeMap::new();
    let mut folders = Vec::from([root.to_path_buf()]);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                found.insert(path.clone(), None);
                folders.push(path);
            } else {
                let written = fs::metadata(&path)?.modified()?;
                found.insert(path.clone(), Some((fs::read(&path)?, written)));
            }
        }
    }
    Ok(found)
}

/// The decision for `request`, checking that asking changed nothing.
fn asked(root: &Path, request: Request) -> io::Result<Decision> {
    let before = held(root)?;
    let decision = resolve(request, &Records::default(), &AtomicBool::new(false));
    assert_eq!(held(root)?, before, "{decision:?}");
    Ok(decision)
}

fn opened(scratch: &Scratch) -> io::Result<Decision> {
    let root = scratch.path();
    asked(root, Request::OpenFolder(root.to_path_buf()))
}

fn manifest(path: PathBuf) -> Request {
    Request::OpenManifest {
        path,
        replacing: None,
    }
}

fn is(refused: &Refusal, path: PathBuf, cause: &Cause) {
    assert_eq!(refused.path(), path);
    assert_eq!(refused.cause(), cause);
    assert!(!cause.message().is_empty());
}

#[test]
fn a_declared_document_is_read_without_looking_for_others() -> Outcome {
    let text = document()?;
    let scratch = folder(&[
        ("Game.fwks", ENTRY),
        ("project.godot", SETTINGS),
        ("graphs/main.fwdoc", &text),
        ("graphs/other.fwdoc", "not a document"),
    ])?;
    let root = scratch.path();
    for request in [
        Request::OpenFolder(root.to_path_buf()),
        Request::ImportFolder(root.to_path_buf()),
        Request::Reopen(root.to_path_buf()),
        manifest(scratch.file("Game.fwks")),
        manifest(scratch.file("GAME.FWKS")),
    ] {
        let Decision::Open(candidate, loaded) = asked(root, request.clone())? else {
            return Err("the project was not opened".into());
        };
        assert_eq!(candidate.root(), root);
        assert_eq!(candidate.request(), &request);
        assert!(candidate.documents().is_empty());
        let declared = candidate.manifest().ok_or("no manifest")?;
        assert_eq!(declared.path(), scratch.file("Game.fwks"));
        assert_eq!(
            loaded.path,
            real(&scratch.file("graphs/main.fwdoc")).map_err(|_| "gone")?
        );
    }
    Ok(())
}

#[test]
fn a_project_without_documents_is_bare() -> Outcome {
    let scratch = folder(&[("Game.fwks", BARE), ("project.godot", SETTINGS)])?;
    let Decision::Bare(candidate) = opened(&scratch)? else {
        return Err("not bare".into());
    };
    assert!(candidate.manifest().is_some() && candidate.documents().is_empty());
    Ok(())
}

#[test]
fn an_unfit_entry_is_repaired_with_the_documents_at_hand() -> Outcome {
    let text = document()?;
    let base = [("project.godot", SETTINGS), ("other.fwdoc", text.as_str())];
    let with = |more: &[(&str, &str)]| folder(&[&base[..], more].concat());

    let absent = with(&[("Game.fwks", ENTRY)])?;
    let damaged = with(&[("Game.fwks", ENTRY), ("graphs/main.fwdoc", "broken")])?;
    let excluded = with(&[
        ("Game.fwks", ENTRY),
        ("graphs/main.fwdoc", &text),
        ("graphs/.gdignore", ""),
    ])?;
    let undeclared = with(&[("Game.fwks", BARE)])?;
    // A damaged document is still a document of the project.
    let main: &[&str] = &["graphs/main.fwdoc", "other.fwdoc"];
    let other: &[&str] = &["other.fwdoc"];
    for (scratch, file, documents) in [
        (&absent, "graphs/main.fwdoc", other),
        (&damaged, "graphs/main.fwdoc", main),
        (&excluded, "graphs/main.fwdoc", other),
        (&undeclared, "Game.fwks", other),
    ] {
        let Decision::Repair(candidate, refused) = opened(scratch)? else {
            return Err(["no repair for ", file].concat().into());
        };
        let documents: Vec<PathBuf> = documents
            .iter()
            .map(|name| scratch.path().join(Path::new(name)))
            .collect();
        assert_eq!(candidate.documents(), documents);
        assert_eq!(refused.path(), scratch.path().join(Path::new(file)));
        assert!(!refused.cause().message().is_empty());
    }
    let cause = |scratch: &Scratch| match opened(scratch) {
        Ok(Decision::Repair(_, refused)) => Some(refused.cause().clone()),
        _ => None,
    };
    assert_eq!(cause(&absent), Some(Cause::Missing));
    assert!(matches!(
        cause(&damaged),
        Some(Cause::File(StoreError::Format(_)))
    ));
    assert_eq!(cause(&excluded), Some(Cause::Excluded));
    assert_eq!(cause(&undeclared), Some(Cause::Undeclared));
    Ok(())
}

#[test]
fn claims_that_cannot_be_settled_are_a_conflict() -> Outcome {
    let two = folder(&[("Game.fwks", BARE), ("other.FWKS", "nonsense")])?;
    let unnamed = folder(&[(".fwks", BARE)])?;
    let nested = folder(&[("Game.fwks/inside.txt", "")])?;
    for (scratch, count, irregular) in [
        (&two, 2, None),
        (&unnamed, 1, Some(Irregular::Unnamed)),
        (&nested, 1, Some(Irregular::Folder)),
    ] {
        // Naming one of them does not choose it.
        for request in [
            Request::OpenFolder(scratch.path().to_path_buf()),
            manifest(scratch.file("Game.fwks")),
        ] {
            let Decision::Conflict(found) = asked(scratch.path(), request)? else {
                return Err("no conflict".into());
            };
            assert_eq!(found.len(), count);
            assert_eq!(found.first().and_then(|held| held.irregular()), irregular);
        }
    }
    Ok(())
}

#[test]
fn what_is_not_understood_or_not_safe_is_rejected() -> Outcome {
    let newer = folder(&[("Game.fwks", "frameworks-project 2\n")])?;
    let broken = folder(&[("Game.fwks", "nonsense")])?;
    let escaping = folder(&[("Game.fwks", "frameworks-project 1\nentry ../out.fwdoc\n")])?;
    for (scratch, problem) in [
        (&newer, Problem::Unsupported),
        (&broken, Problem::Header),
        (&escaping, Problem::Entry),
    ] {
        let Decision::Rejected(refused) = opened(scratch)? else {
            return Err("not rejected".into());
        };
        is(
            &refused,
            scratch.file("Game.fwks"),
            &Cause::Manifest(problem),
        );
    }
    // A file stands where the way to the entry needs a folder.
    let through = folder(&[
        ("Game.fwks", "frameworks-project 1\nentry a.fwdoc/b.fwdoc\n"),
        ("project.godot", SETTINGS),
        ("a.fwdoc", ""),
    ])?;
    let Decision::Rejected(refused) = opened(&through)? else {
        return Err("the way was followed".into());
    };
    let named = through.path().join("a.fwdoc").join("b.fwdoc");
    is(&refused, named, &Cause::Redirected);

    let empty = Scratch::new()?;
    let absent = empty.file("absent");
    let Decision::Rejected(refused) = asked(empty.path(), Request::Reopen(absent.clone()))? else {
        return Err("a missing folder was taken".into());
    };
    is(&refused, absent, &Cause::File(StoreError::NotFound));
    Ok(())
}

#[test]
fn a_manifest_without_readable_settings_is_incomplete() -> Outcome {
    let without = folder(&[("Game.fwks", BARE)])?;
    let Decision::Incomplete(refused) = opened(&without)? else {
        return Err("complete".into());
    };
    is(&refused, without.file("project.godot"), &Cause::Missing);
    let broken = folder(&[("Game.fwks", BARE), ("project.godot", "[application\n")])?;
    let Decision::Incomplete(refused) = opened(&broken)? else {
        return Err("complete".into());
    };
    assert_eq!(refused.path(), broken.file("project.godot"));
    assert!(matches!(refused.cause(), Cause::Told(_)));
    Ok(())
}

#[test]
fn a_folder_without_a_manifest_is_told_by_what_it_holds() -> Outcome {
    let upgrade = folder(&[("project.godot", SETTINGS), ("kept/a.fwdoc", "broken")])?;
    let Decision::Upgrade(candidate) = opened(&upgrade)? else {
        return Err("no upgrade".into());
    };
    assert_eq!(candidate.documents().len(), 1);
    assert!(candidate.manifest().is_none());

    let review = folder(&[("project.godot", SETTINGS)])?;
    let Decision::Review(candidate) = opened(&review)? else {
        return Err("no review".into());
    };
    assert!(candidate.documents().is_empty() && candidate.manifest().is_none());

    let loose = folder(&[("a.fwdoc", "")])?;
    let Decision::Documents(candidate) = opened(&loose)? else {
        return Err("no documents".into());
    };
    assert_eq!(candidate.documents(), [loose.file("a.fwdoc")]);

    let empty = Scratch::new()?;
    let Decision::NoProject(root) = opened(&empty)? else {
        return Err("a project".into());
    };
    assert_eq!(root, empty.path());

    // Settings that cannot be read do not say there is no project.
    let unsure = folder(&[("project.godot", "[application\n")])?;
    assert!(matches!(opened(&unsure)?, Decision::Rejected(_)));
    Ok(())
}

#[test]
fn a_file_that_is_not_the_manifest_opens_no_other() -> Outcome {
    let scratch = folder(&[("Game.fwks", BARE), ("project.godot", SETTINGS)])?;
    let none = folder(&[("project.godot", SETTINGS)])?;
    for path in [
        scratch.file("Renamed.fwks"),
        scratch.file("project.godot"),
        scratch.file("gone/Game.fwks"),
        none.file("Game.fwks"),
    ] {
        let Decision::Locate(wanted) = asked(scratch.path(), manifest(path.clone()))? else {
            return Err("another file was opened".into());
        };
        assert_eq!(wanted, path);
    }
    Ok(())
}

#[test]
fn interrupted_work_comes_first_and_is_left_as_it_is() -> Outcome {
    let scratch = folder(&[("Game.fwks", "nonsense"), ("top.txt", "before")])?;
    let state = Scratch::new()?;
    let journals = state.file("journals");
    let records = Records {
        journals: Some(journals.clone()),
        state: Some(state.path().to_path_buf()),
    };
    let root = scratch.path().to_path_buf();
    let ask = || {
        resolve(
            Request::OpenFolder(root.clone()),
            &records,
            &AtomicBool::new(false),
        )
    };
    // Nothing recorded: the folder is looked at.
    assert!(matches!(ask(), Decision::Rejected(_)));

    let batch = Batch {
        files: Vec::from([builder::Replace {
            path: "top.txt".into(),
            before: b"before".to_vec(),
            after: b"after".to_vec(),
        }]),
        moves: Vec::new(),
        pairs: Vec::new(),
    };
    apply(state.path(), &root, &batch, |step| match step {
        Step::Cleanup => Err(io::Error::other("stopped")),
        _ => Ok(()),
    })?;
    let before = (held(&root)?, held(state.path())?);
    let Decision::Recover { root: found, left } = ask() else {
        return Err("the record was passed over".into());
    };
    assert_eq!((found, left), (root.clone(), Interrupted::Files));
    assert_eq!((held(&root)?, held(state.path())?), before);

    fs::create_dir_all(&journals)?;
    fs::write(journals.join("1.fwjournal"), "unfinished")?;
    let before = (held(&root)?, held(state.path())?);
    assert!(matches!(
        ask(),
        Decision::Recover {
            left: Interrupted::Saves,
            ..
        }
    ));
    assert_eq!((held(&root)?, held(state.path())?), before);

    // A folder of journals that cannot be listed is not "nothing pending".
    fs::remove_dir_all(&journals)?;
    fs::write(&journals, "")?;
    let Decision::Rejected(refused) = ask() else {
        return Err("an unread record was taken as none".into());
    };
    assert_eq!(refused.path(), journals);
    Ok(())
}

#[test]
fn a_cancelled_request_decides_nothing() -> Outcome {
    let scratch = folder(&[("project.godot", SETTINGS)])?;
    let decision = resolve(
        Request::OpenFolder(scratch.path().to_path_buf()),
        &Records::default(),
        &AtomicBool::new(true),
    );
    assert!(matches!(decision, Decision::Cancelled));
    Ok(())
}
