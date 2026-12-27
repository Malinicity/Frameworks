//! Lines, names, locals and statics of a shared library with debug information
//! of its own, and of one with none.

use super::Session;
use crate::sys::{EventKind, fixtures, same_path};
use crate::{Breakpoint, Error, Local, ReceiverRole, Stop};
use std::path::{Path, PathBuf};
use std::process::Command;

type Outcome = Result<(), Box<dyn std::error::Error>>;

const SOURCE: &str = include_str!("../sys/fixtures/library.rs");

/// Build the library of the tests, alone in a folder of its own.
fn built() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let own = std::process::id().to_string();
    let name = ["debugger-library-", &own].concat();
    let folder = std::env::current_exe()?.with_file_name(name);
    std::fs::create_dir_all(&folder)?;
    let library = folder.join("libfixture.so");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sys/fixtures/library.rs");
    let status = Command::new("rustc")
        .args(["--edition=2024", "--crate-type=cdylib"])
        .args(["--crate-name=fixture", "-Cdebuginfo=2", "-o"])
        .arg(&library)
        .arg(source)
        .status()?;
    if !status.success() {
        return Err("the library of the tests was not built".into());
    }
    Ok(library)
}

fn at(file: &str, line: u32) -> Breakpoint {
    Breakpoint {
        file: String::from(file),
        line,
        role: ReceiverRole::Unavailable,
        use_depth: None,
    }
}

fn gauge(session: &Session) -> Result<(u64, u64), Box<dyn std::error::Error>> {
    let address = session.target.symbol_address("fixture::tables::GAUGE")?;
    let address = address.ok_or("the static has no address")?;
    let mut word = [0u8; 8];
    session.target.read(address, &mut word)?;
    Ok((address, u64::from_le_bytes(word)))
}

#[test]
fn a_breakpoint_in_a_shared_library_is_hit_each_time_it_is_loaded() -> Outcome {
    let library = built()?;
    let line = SOURCE
        .lines()
        .position(|held| held.ends_with("// stops here"));
    let line = u32::try_from(line.ok_or("no line is marked")?)? + 1;
    let mut launch = fixtures::debugged(fixtures::USES)?;
    launch
        .arguments
        .extend(["--skip".into(), library.clone().into()]);
    launch.library = Some(library.clone());
    let mut session = Session::launch(&launch)?;
    session.add_breakpoint(at("fixtures/library.rs", line))?;
    for _ in 0..2 {
        let stop = session.run(fixtures::PATIENCE)?;
        let Stop::Breakpoint { index: 0, frame } = stop else {
            return Err("the breakpoint was not reached".into());
        };
        assert_eq!(frame.line, Some(line));
        assert_eq!(frame.function.as_deref(), Some("fixture::fixture_entry"));
        let file = frame.file.as_deref();
        let ends = |held: &str| held.ends_with("/src/sys/fixtures/library.rs");
        assert!(file.is_some_and(ends), "{file:?}");
        assert_eq!(session.local("p0"), Local::Known(7));
        assert_eq!(session.local("doubled"), Local::Known(14));
        assert_eq!(session.local("missing"), Local::Unavailable);
        // Each load has the static the file states, whatever was written to
        // the one before.
        let (address, held) = gauge(&session)?;
        assert_eq!(held, 5);
        session
            .target
            .write(address, &fixtures::GAUGED.to_le_bytes())?;
    }
    // The program checks that it read what was written.
    assert_eq!(session.run(fixtures::PATIENCE)?, Stop::Exited(0));
    let folder = library.parent().ok_or("the library has no folder")?;
    std::fs::remove_file(&library)?;
    std::fs::remove_dir(folder)?;
    Ok(())
}

#[test]
fn a_library_without_debug_information_cannot_hold_a_breakpoint() -> Outcome {
    let (library, _) = fixtures::library()?;
    let mut launch = fixtures::debugged(fixtures::LOADS)?;
    launch.library = Some(library.clone());
    let mut session = Session::launch(&launch)?;
    session.add_breakpoint(at("src/lib.rs", 1))?;
    named(session.run(fixtures::PATIENCE), &library)
}

/// The refusal says which file lacks what was needed.
fn named<T>(refused: Result<T, Error>, library: &Path) -> Outcome {
    let Err(Error::NoSymbols(why)) = &refused else {
        return Err("a refusal other than NoSymbols".into());
    };
    let library = library.to_str().ok_or("a path that is no text")?;
    assert!(why.contains(library), "{why}");
    Ok(())
}

/// Without its debug information no line holds code: that is what is said of
/// a breakpoint asked for once the library is loaded, not that the line asked
/// for has none.
#[test]
fn a_breakpoint_asked_late_of_such_a_library_says_what_is_missing() -> Outcome {
    let (library, _) = fixtures::library()?;
    let mut launch = fixtures::debugged(fixtures::LOADS)?;
    launch.library = Some(library.clone());
    let mut session = Session::launch(&launch)?;
    loop {
        let event = fixtures::next(&mut session.target)?;
        session.handle(&event)?;
        if let EventKind::Loaded { path, .. } = &event.kind
            && same_path(path, &library)
        {
            break;
        }
    }
    named(session.add_breakpoint(at("src/lib.rs", 1)), &library)
}
