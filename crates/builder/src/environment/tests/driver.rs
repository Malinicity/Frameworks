//! What is taken as the linker and the C library, told by a fake driver.

use super::super::linker::{FILES, Native, validate};
use super::super::{Component, Finding, FindingKind, Refusal};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A compiler driver and C library that answer from the files beside them.
const FAKE: &str = r##"
use std::io::Write;

fn main() -> std::process::ExitCode {
    let Ok(me) = std::env::current_exe() else {
        return 2.into();
    };
    let Some(folder) = me.parent() else {
        return 2.into();
    };
    if folder.join("fails").exists() {
        return 1.into();
    }
    let told = |name: &str| std::fs::read(folder.join(name)).unwrap_or_default();
    let argument = std::env::args().nth(1).unwrap_or_default();
    let answered = if me.file_name().is_some_and(|name| name == "libc.so.6") {
        std::io::stdout().write_all(&told("version"))
    } else if argument == "-v" {
        std::io::stderr().write_all(&told("banner"))
    } else if let Some(name) = argument.strip_prefix("-print-file-name=") {
        let file = folder.join(name);
        let held = if file.exists() { file } else { name.into() };
        std::io::stdout().write_all(held.as_os_str().as_encoded_bytes())
    } else {
        return 2.into();
    };
    if answered.is_err() {
        return 2.into();
    }
    0.into()
}
"##;

/// A folder with such a `cc` and every file a link takes.
fn fake(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/builder-unit-cc")
        .join(name);
    match fs::remove_dir_all(&folder) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    fs::create_dir_all(&folder)?;
    let folder = fs::canonicalize(folder)?;
    crate::fake::program(&folder.join("cc"), FAKE)?;
    for (file, _) in FILES {
        // A link, not a copy: a file just written may be refused when run.
        if file == "libc.so.6" {
            fs::hard_link(folder.join("cc"), folder.join(file))?;
        } else {
            fs::write(folder.join(file), file)?;
        }
    }
    let banner = "Target: x86_64-pc-linux-gnu\ngcc version 16.2.1 (GCC)\n";
    fs::write(folder.join("banner"), banner)?;
    let version = "GNU C Library (GNU libc) stable release version 2.40.\n";
    fs::write(folder.join("version"), version)?;
    Ok(folder)
}

fn taken(folder: &Path) -> Result<Native, Vec<Finding>> {
    match validate(&folder.join("cc"), folder, &AtomicBool::new(false)) {
        Ok(native) => Ok(native),
        Err(Refusal::Lacks(found)) => Err(found),
        Err(Refusal::Failed(_)) => Err(Vec::new()),
    }
}

fn lacks(folder: &Path) -> Vec<(Component, FindingKind)> {
    let found = taken(folder).err().into_iter().flatten();
    found.map(|held| (held.component, held.kind)).collect()
}

#[test]
fn a_whole_c_library_is_taken_and_every_missing_file_is_named() -> Outcome {
    let folder = fake("whole")?;
    let native = taken(&folder).map_err(|_| "refused")?;
    assert_eq!(native.linker, folder.join("cc"));
    assert_eq!(
        (native.linker_version.as_str(), native.version.as_str()),
        ("16.2.1", "2.40")
    );
    assert_eq!(native.files.len(), FILES.len());

    fs::remove_file(folder.join("crtbeginS.o"))?;
    fs::remove_file(folder.join("libc.so"))?;
    let found = taken(&folder).err().ok_or("taken without its files")?;
    let told: Vec<_> = found.iter().map(|held| held.detail.as_str()).collect();
    assert_eq!(
        told,
        [
            "crtbeginS.o was not found; install gcc",
            "libc.so was not found; install glibc"
        ]
    );
    let missing = (Component::SystemLibraries, FindingKind::Missing);
    assert_eq!(lacks(&folder), [missing, missing]);
    Ok(())
}

#[test]
fn an_unrelated_cc_or_c_library_is_refused() -> Outcome {
    let folder = fake("unrelated")?;
    fs::write(folder.join("banner"), "cc: a C compiler of my own\n")?;
    let unusable = (Component::Linker, FindingKind::Unusable);
    assert_eq!(lacks(&folder), [unusable]);

    let folder = fake("another-library")?;
    fs::write(folder.join("version"), "musl libc (x86_64)\n")?;
    let other = (Component::SystemLibraries, FindingKind::Unusable);
    assert_eq!(lacks(&folder), [other]);
    Ok(())
}

#[test]
fn a_cc_that_fails_or_cannot_run_is_a_lack_of_the_linker() -> Outcome {
    let folder = fake("failing")?;
    fs::write(folder.join("fails"), "")?;
    let unusable = (Component::Linker, FindingKind::Unusable);
    assert_eq!(lacks(&folder), [unusable]);

    let empty = folder.join("empty");
    fs::create_dir(&empty)?;
    assert_eq!(lacks(&empty), [unusable]);
    Ok(())
}
