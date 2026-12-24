//! What is kept of the classes of a project, and what of an engine's answer is believed.

use super::*;
use std::thread;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn catalog(version: &str) -> Result<Catalog, &'static str> {
    Catalog::new(version, Vec::new(), Vec::new()).ok_or("no catalog")
}

fn folder(name: &str) -> std::io::Result<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/project-cache")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::create_dir_all(root.join("a"))?;
    fs::create_dir_all(root.join("b"))?;
    Ok(root)
}

const MANIFEST: &str = "[extension]\nidentity=\"acme.items\"\nprovenance=\"tests\"\nversion=\"1\"\ncompatibility_minimum=\"4.8\"\n";

/// A project with one manifest, and a store that read its classes while it had it.
fn read_with_a_manifest(name: &str) -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error>> {
    let root = folder(name)?;
    let (store, project) = (root.join("a"), root.join("b"));
    fs::write(project.join("items.gdextension"), "")?;
    fs::write(project.join("items.fwext"), MANIFEST)?;
    let kept = place(&store, &project);
    fs::create_dir_all(kept.parent().ok_or("no folder")?)?;
    let held = entry(
        &identity("engine", 1, 1),
        &["items.fwext"],
        &catalog("4.8")?,
    );
    fs::write(&kept, held)?;
    Ok((store, project))
}

fn refusal(store: &Path, project: &Path) -> Result<String, &'static str> {
    let idle = AtomicBool::new(false);
    let refused = check_manifests(store, project, &idle);
    Ok(refused.err().ok_or("nothing was refused")?.to_string())
}

#[test]
fn a_manifest_as_it_was_read_passes() -> Outcome {
    let (store, project) = read_with_a_manifest("unchanged")?;
    check_manifests(&store, &project, &AtomicBool::new(false))?;
    Ok(())
}

#[test]
fn a_manifest_broken_after_the_classes_were_read_is_refused_with_its_line() -> Outcome {
    let (store, project) = read_with_a_manifest("broken")?;
    let broken = [MANIFEST, "[nonsense]\n"].concat();
    fs::write(project.join("items.fwext"), broken)?;
    let why = refusal(&store, &project)?;
    assert!(why.contains("items.fwext:6"), "{why}");
    Ok(())
}

#[test]
fn a_manifest_removed_after_the_classes_were_read_is_refused_by_name() -> Outcome {
    let (store, project) = read_with_a_manifest("removed")?;
    fs::remove_file(project.join("items.fwext"))?;
    let why = refusal(&store, &project)?;
    assert!(
        why.contains("removed") && why.contains("items.fwext"),
        "{why}"
    );
    Ok(())
}

#[test]
fn another_engine_or_other_extensions_do_not_take_what_was_kept() -> Outcome {
    let held = entry(&identity("engine-a", 7, 1), &[], &catalog("4.8")?);
    assert!(opened(&held, &identity("engine-a", 7, 1)).is_some());
    assert!(opened(&held, &identity("engine-b", 7, 1)).is_none());
    assert!(opened(&held, &identity("engine-a", 8, 1)).is_none());
    assert!(
        opened(&held, &identity("engine-a", 7, 2)).is_none(),
        "manifests"
    );
    // What an earlier reader kept is not read.
    assert!(opened(&write(&catalog("4.8")?), &identity("engine-a", 7, 1)).is_none());
    Ok(())
}

#[test]
fn what_was_kept_without_saying_its_native_code_is_not_taken() -> Outcome {
    // The library of the game holds the classes of the cores and is not among the inputs.
    let unsaid = [HEAD, PROJECT_READER, "engine", BINDING, READER, "7", "1"].join(" ");
    let held = entry(&unsaid, &[], &catalog("4.8")?);
    assert!(opened(&held, &identity("engine", 7, 1)).is_none());
    Ok(())
}

#[test]
fn two_writers_leave_one_whole_answer_with_its_own_identity() -> Outcome {
    let root = folder("writers")?;
    let kept = root.join("kept");
    let first = entry(&identity("engine", 1, 1), &[], &catalog("one")?);
    let second = entry(&identity("engine", 2, 1), &[], &catalog("two")?);
    let idle = AtomicBool::new(false);
    let (a, b) = (root.join("a"), root.join("b"));
    thread::scope(|scope| {
        let one = scope.spawn(|| publish(&a, &kept, &first, &idle).map_err(|e| e.to_string()));
        let two = scope.spawn(|| publish(&b, &kept, &second, &idle).map_err(|e| e.to_string()));
        let done = [one.join(), two.join()];
        assert!(done.iter().all(Result::is_ok));
    });
    let left = fs::read_to_string(&kept)?;
    assert!(left == first || left == second, "{left}");
    Ok(())
}

#[test]
fn a_cancelled_answer_leaves_what_was_kept() -> Outcome {
    let root = folder("cancelled")?;
    let kept = root.join("kept");
    fs::write(&kept, "before")?;
    let cancelled = AtomicBool::new(true);
    assert!(publish(&root.join("a"), &kept, "after", &cancelled).is_err());
    assert_eq!(fs::read_to_string(&kept)?, "before");
    Ok(())
}

#[test]
fn an_extension_that_did_not_load_is_a_failure_though_the_engine_ends_well() {
    let files = ["addons/a/a.gdextension", "addons/a/a.dll"];
    let answer = |stdout: &str, stderr: &str| Answer {
        success: true,
        code: Some(0),
        stdout: stdout.to_owned(),
        stderr: stderr.to_owned(),
    };
    let failed = answer(
        MARKER,
        "ERROR: Error loading extension: 'res://addons/a/a.gdextension'.",
    );
    let why = unloaded(&failed, &files);
    assert!(why.is_some_and(|why| why.contains("a.gdextension")));
    let library = answer(MARKER, "ERROR: Can't open: C:\\p\\addons\\a\\a.dll");
    assert!(unloaded(&library, &files).is_some());
    assert!(unloaded(&answer("", ""), &files).is_some(), "no marker");
    let fine = answer(MARKER, "WARNING: addons/a/a.dll is old");
    assert_eq!(unloaded(&fine, &files), None);
}
