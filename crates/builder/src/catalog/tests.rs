//! What a passive read of the stored catalog takes, told from the files alone.

use super::*;
use std::time::{Duration, SystemTime};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The header an engine of the game's platform wrote.
const REAL: &str = "Godot Engine v4.8.stable.steam";

fn folder(name: &str) -> io::Result<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/passive-catalog")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::create_dir_all(root.join(FOLDER))?;
    Ok(root)
}

/// A snapshot of `engine` in the file `name`, written `age` seconds ago.
fn keep(root: &Path, name: &str, engine: &str, age: u64) -> Outcome {
    let catalog = Catalog::new(engine, Vec::new(), Vec::new()).ok_or("no catalog")?;
    let path = root.join(FOLDER).join(name);
    fs::write(&path, write(&catalog))?;
    let then = SystemTime::now() - Duration::from_secs(age);
    fs::File::options()
        .write(true)
        .open(&path)?
        .set_modified(then)?;
    Ok(())
}

fn listed(root: &Path) -> io::Result<Vec<(PathBuf, Vec<u8>)>> {
    let mut held = Vec::new();
    for entry in fs::read_dir(root.join(FOLDER))? {
        let path = entry?.path();
        held.push((path.clone(), fs::read(path)?));
    }
    held.sort();
    Ok(held)
}

#[test]
fn only_a_stable_engine_of_the_version_is_compatible() {
    for engine in [
        REAL,
        "Godot Engine v4.8.1.stable.official",
        "Godot Engine v4.8-stable",
    ] {
        assert!(compatible(engine), "{engine}");
    }
    for engine in [
        "Godot Engine v4.80.stable.official",
        "Godot Engine v4.9.stable.official",
        "Godot Engine v4.8.beta1.official",
        "Godot Engine v4.8.rc2.official",
        "Godot Engine v4.8-rc1",
        "4.8.stable",
        "",
    ] {
        assert!(!compatible(engine), "{engine}");
    }
}

#[test]
fn the_newest_compatible_snapshot_of_this_build_is_read_and_nothing_is_written() -> Outcome {
    let root = folder("newest")?;
    let ours = |digest: &str| [digest, &suffix()].concat();
    keep(&root, &ours("0a"), "Godot Engine v4.8.stable.old", 400)?;
    keep(&root, &ours("0b"), REAL, 300)?;
    keep(&root, &ours("0c"), "Godot Engine v4.9.stable.steam", 200)?;
    let other_binding = ["0d-0.5.5-", READER, ".", EXTENSION].concat();
    keep(
        &root,
        &other_binding,
        "Godot Engine v4.8.stable.binding",
        100,
    )?;
    keep(
        &root,
        "0e-0.5.6-0.fwcatalog",
        "Godot Engine v4.8.stable.reader",
        90,
    )?;
    keep(
        &root,
        &ours("not a digest"),
        "Godot Engine v4.8.stable.name",
        80,
    )?;
    fs::write(root.join(FOLDER).join(ours("0f")), "damaged")?;
    let before = listed(&root)?;
    let idle = AtomicBool::new(false);
    let found = last_stored(&root, &idle).ok_or("nothing was read")?;
    assert_eq!(found.catalog.engine(), REAL);
    assert!(!found.current);
    assert!(last_stored(&root, &AtomicBool::new(true)).is_none());
    assert_eq!(listed(&root)?, before);
    let absent = root.join("absent");
    assert!(last_stored(&absent, &idle).is_none());
    assert!(!absent.exists());
    Ok(())
}
