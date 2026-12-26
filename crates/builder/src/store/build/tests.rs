//! What a publication stages, and what it refuses to.

use super::*;
use crate::portable::tests::Elf;

/// A store of its own and the description of a Debug generation.
fn debug_store(name: &str) -> Result<(PathBuf, Store, Manifest), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let store = Store::open(&root)?;
    let description = Manifest {
        number: 0,
        identity: String::new(),
        engine: String::new(),
        api: String::new(),
        profile: Profile::Debug,
        sources: None,
        library: Part {
            name: String::new(),
            size: 0,
            sum: 0,
        },
    };
    Ok((root, store, description))
}

#[test]
fn a_staging_that_fails_half_way_leaves_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let (root, store, mut description) = debug_store("builder-unit-half-staged")?;
    // A library with the lines of its code and nothing of its variables.
    let lines = Elf {
        carried: &[".debug_line"],
        ..Elf::default()
    };
    for held in [b"not a library".to_vec(), lines.bytes()] {
        let artifact = root.join("library.so");
        fs::write(&artifact, held)?;
        let staged = store.stage(&artifact, &mut description);
        assert!(matches!(staged, Err(StoreError::Refused(_))));
        assert_eq!(fs::read_dir(root.join("generations"))?.count(), 0);
    }
    Ok(())
}

#[test]
fn a_debug_library_is_staged_alone_with_its_symbols() -> Result<(), Box<dyn std::error::Error>> {
    let (root, store, mut description) = debug_store("builder-unit-staged-debug")?;
    let debugged = Elf {
        carried: &[".debug_info", ".debug_line"],
        ..Elf::default()
    };
    let artifact = root.join("library.so");
    fs::write(&artifact, debugged.bytes())?;
    let staging = store.stage(&artifact, &mut description)?;
    description.check_files(&staging, true)?;
    // The marker, the library and the manifest.
    assert_eq!(fs::read_dir(&staging)?.count(), 3);
    Ok(())
}
