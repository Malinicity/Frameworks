//! Lines, names, locals and statics of a library with a PDB of its own, and of
//! one with none.

use super::Session;
use super::tests::{LIMIT, debugged, next};
use crate::sys::{self, fixtures};
use crate::{Breakpoint, Error, Local, ReceiverRole, Stop};
use std::path::{Path, PathBuf};
use std::process::Command;

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// How the program is told what to run when it is the one debugged.
const USES: &str = "uses-the-library-of-the-tests";
const SOURCE: &str = include_str!("../sys/fixtures/library.rs");
/// What ends the name of the library, by which the debuggee finds its path.
const BUILT: &str = "fixture.dll";

/// What the debugged process runs for these tests.
pub(super) fn debuggee(told: impl Fn(&str) -> bool) {
    if told(USES) {
        let path = std::env::args().find(|held| held.ends_with(BUILT));
        let used = path.map(|path| fixtures::use_library(Path::new(&path)));
        assert!(matches!(used, Some(Ok(()))), "{used:?}");
    }
}

/// Build the library of the tests, alone in a folder of its own.
fn built(test: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let own = std::process::id().to_string();
    let name = ["debugger-library-", test, "-", &own].concat();
    let folder = std::env::current_exe()?.with_file_name(name);
    std::fs::create_dir_all(&folder)?;
    let library = folder.join(BUILT);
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
    let address = sys::symbol_address(session.process, "fixture::tables::GAUGE");
    let address = address.ok_or("the static has no address")?;
    let mut word = [0u8; 8];
    sys::read(session.process, address, &mut word)?;
    Ok((address, u64::from_le_bytes(word)))
}

/// Where the source of the library is, as its PDB names it.
fn source() -> String {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"src\sys\fixtures\library.rs");
    source.to_string_lossy().replace('/', r"\")
}

/// The debuggee about to load `library`, which is the one debugged.
fn using(library: &Path) -> Result<Session, Box<dyn std::error::Error>> {
    let mut launch = debugged(USES)?;
    launch.arguments.extend(["--skip".into(), library.into()]);
    // Another spelling of the same file is that file.
    let spelled = library.to_string_lossy().to_uppercase();
    launch.library = Some(PathBuf::from(spelled));
    launch.symbols.extend(library.parent().map(PathBuf::from));
    Ok(Session::launch(&launch)?)
}

/// The library is loaded, unloaded and loaded again: the breakpoint is put into
/// each load, and nothing of the one before is left.
#[test]
fn a_breakpoint_in_a_shared_library_is_hit_each_time_it_is_loaded() -> Outcome {
    let library = built("loaded")?;
    let line = marked("// stops here")?;
    let mut session = using(&library)?;
    session.add_breakpoint(at(&source(), line))?;
    for _ in 0..2 {
        let stop = session.run(LIMIT)?;
        let Stop::Breakpoint { index: 0, frame } = stop else {
            return Err("the breakpoint was not reached".into());
        };
        assert_eq!(frame.line, Some(line));
        let function = frame.function.as_deref();
        assert!(
            function.is_some_and(|name| name.ends_with("fixture_entry")),
            "{function:?}"
        );
        let file = frame.file.as_deref();
        let ends = |held: &str| held.ends_with("library.rs");
        assert!(file.is_some_and(ends), "{file:?}");
        assert_eq!(session.local("p0"), Local::Known(7));
        assert_eq!(session.local("doubled"), Local::Known(14));
        assert_eq!(session.local("missing"), Local::Unavailable);
        // Each load has the static the file states, whatever was written to
        // the one before.
        let (address, held) = gauge(&session)?;
        assert_eq!(held, 5);
        sys::write(session.process, address, &fixtures::GAUGED.to_le_bytes())?;
    }
    // The program checks that it read what was written.
    assert_eq!(session.run(LIMIT)?, Stop::Exited(0));
    assert!(session.traps.is_empty(), "a trap outlived its library");
    assert!(session.module.is_none());
    drop(session);
    removed(&library)
}

/// The line of the library marked with `mark`.
fn marked(mark: &str) -> Result<u32, Box<dyn std::error::Error>> {
    let line = SOURCE.lines().position(|held| held.ends_with(mark));
    Ok(u32::try_from(line.ok_or("no line is marked")?)? + 1)
}

/// A name is read where it is in reach, and the latest of its `let`s.
#[test]
fn parameters_and_lets_are_read_by_the_block_they_are_in() -> Outcome {
    let library = built("blocks")?;
    let mut session = using(&library)?;
    let source = source();
    let marks = [
        ("// nothing named yet", None, None),
        ("// one named", Some(14), None),
        ("// all named", Some(15), Some(14)),
    ];
    let call = session.add_breakpoint(at(&source, marked("// calls")?))?;
    for (mark, ..) in marks {
        session.add_breakpoint(at(&source, marked(mark)?))?;
    }
    let stopped = |session: &mut Session| match session.run(LIMIT)? {
        Stop::Breakpoint { index, .. } => Ok::<_, Box<dyn std::error::Error>>(index),
        _ => Err("a stop other than a breakpoint".into()),
    };
    // At its entry a function has stored nothing yet: nothing reads there.
    assert_eq!(stopped(&mut session)?, call);
    let entry = sys::symbol_address(session.process, "fixture_blocks");
    let entry = entry.ok_or("no address")?;
    let own = marks.len() + 1;
    session.claim(entry, own, (ReceiverRole::Unavailable, None))?;
    assert_eq!(stopped(&mut session)?, own);
    assert_eq!(session.local("p0"), Local::Unavailable);
    for (index, (mark, doubled, small)) in marks.into_iter().enumerate() {
        assert_eq!(stopped(&mut session)?, index + 1);
        let read = |name, size| {
            let regs = sys::registers(session.held.ok_or(Error::NotStopped)?.focus)?;
            Ok::<_, Box<dyn std::error::Error>>(session.read_in(&regs, name, size))
        };
        let known = |value: Option<u64>| value.map_or(Local::Unavailable, Local::Known);
        assert_eq!(read("p0", 8)?, Local::Known(7), "{mark}");
        assert_eq!(read("doubled", 8)?, known(doubled), "{mark}");
        assert_eq!(read("small", 4)?, known(small), "{mark}");
    }
    drop(session);
    removed(&library)
}

fn removed(library: &Path) -> Outcome {
    let folder = library.parent().ok_or("the library has no folder")?;
    Ok(std::fs::remove_dir_all(folder)?)
}

/// The system's library of this name has no PDB.
fn without_symbols() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = std::env::var_os("SystemRoot").ok_or("no system folder")?;
    Ok(PathBuf::from(root).join(r"System32\ntdll.dll"))
}

/// Loading its symbols fails, here because none were started for the process:
/// the refusal says for which file.
#[test]
fn a_library_whose_symbols_cannot_be_loaded_is_named() -> Outcome {
    let mut launch = debugged(USES)?;
    launch.library = Some(without_symbols()?);
    let mut session = Session::launch_with(&launch, &[], |_, _| Ok(()))?;
    session.add_breakpoint(at("events.rs", 1))?;
    let why = loop {
        let event = next()?;
        // The images before it cannot be made known either, which is not this.
        if let Err(Error::NoSymbols(why)) = session.handle(&event) {
            break why;
        }
    };
    assert!(why.to_lowercase().contains("ntdll.dll"), "{why}");
    assert!(!why.starts_with("no PDB for "), "{why}");
    Ok(())
}

/// The refusal of a library without lines says which file it is.
fn named<T>(refused: Result<T, Error>) -> Outcome {
    let Err(Error::NoSymbols(why)) = &refused else {
        return Err("not refused for its symbols".into());
    };
    assert!(why.to_lowercase().contains("ntdll.dll"), "{why}");
    Ok(())
}

#[test]
fn a_library_without_a_pdb_has_no_symbols_to_break_on() -> Outcome {
    let mut launch = debugged(USES)?;
    launch.library = Some(without_symbols()?);
    let mut session = Session::launch(&launch)?;
    session.add_breakpoint(at("events.rs", 1))?;
    named(session.run(LIMIT))
}

/// Without its PDB no line holds code: that is what is said of a breakpoint
/// asked for once the library is loaded, not that the line has none.
#[test]
fn a_breakpoint_asked_late_of_such_a_library_says_what_is_missing() -> Outcome {
    let mut launch = debugged(USES)?;
    launch.library = Some(without_symbols()?);
    let mut session = Session::launch(&launch)?;
    while session.module.is_none() {
        let event = next()?;
        session.handle(&event)?;
    }
    named(session.add_breakpoint(at("events.rs", 1)))
}
