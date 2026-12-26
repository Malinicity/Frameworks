//! Reading what Cargo says: tolerant of what it adds, strict about what a
//! build needs as evidence.

use crate::environment::Engine;
use crate::json::{Json, parse};
use crate::paths;
use crate::report::{Level, Report};
use crate::store::{Profile, Store, identity};
use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn report(lines: &[&str]) -> Report {
    let mut report = Report::default();
    for line in lines {
        report.line(line);
    }
    report
}

const FINISHED: &str = r#"{"reason":"build-finished","success":true}"#;

fn artifact(name: &str, kind: &str, file: &str) -> String {
    [
        r#"{"reason":"compiler-artifact","package_id":"x","target":{"name":""#,
        name,
        r#"","kind":[""#,
        kind,
        r#""]},"filenames":[""#,
        file,
        r#""]}"#,
    ]
    .concat()
}

#[test]
fn escapes_decode_to_the_characters_they_name() -> Outcome {
    let parsed = parse(r#""é😀 \r\n\t\"\\\/""#);
    let Some(Json::Text(text)) = parsed else {
        return Err("the string did not parse".into());
    };
    assert_eq!(text, "é😀 \r\n\t\"\\/");
    Ok(())
}

#[test]
fn broken_text_is_refused_instead_of_guessed() {
    for broken in [
        r#""\ud83d""#,
        r#""\ud83dx""#,
        r#""\ud83dA""#,
        r#""\ude00""#,
        r#""\q""#,
        r#"{"a":1"#,
        r#"{"a":1} trailing"#,
        r#"[1,]"#,
    ] {
        assert!(parse(broken).is_none(), "{broken} should not parse");
    }
    let deep = ["[".repeat(200), "]".repeat(200)].concat();
    assert!(parse(&deep).is_none(), "nesting past the bound is refused");
}

#[test]
fn what_cargo_adds_later_is_tolerated() {
    let found = report(&[
        r#"{"reason":"a-kind-from-the-future","anything":[1,2,{"x":null}]}"#,
        r#"{"reason":"build-script-executed","package_id":"p","extra":true}"#,
        r#"{"reason":"build-finished","success":true,"new_field":"ok"}"#,
    ]);
    assert!(found.success);
    assert!(found.diagnostics.is_empty() && found.library.is_none());
}

#[test]
fn a_build_is_not_a_success_without_its_finishing_evidence() {
    let truncated = report(&[
        &artifact("frameworks_game", "cdylib", "a.so"),
        r#"{"reason":"build-finished","succ"#,
    ]);
    assert!(!truncated.success, "a cut message is not evidence");
    assert!(!report(&[]).success);
    let failed = report(&[r#"{"reason":"build-finished","success":false}"#]);
    assert!(!failed.success);
    assert!(report(&[FINISHED]).success);
}

#[test]
fn only_the_game_crates_own_library_is_the_artifact() {
    let found = report(&[
        &artifact("a_dependency", "cdylib", "libdep.so"),
        &artifact("frameworks_game", "rlib", "game.rlib"),
        &artifact("frameworks_game", "cdylib", "libframeworks_game.so"),
        FINISHED,
    ]);
    assert_eq!(
        found.library.as_deref().and_then(|path| path.to_str()),
        Some("libframeworks_game.so")
    );
}

#[test]
fn a_diagnostic_keeps_its_primary_span_in_utf8_bytes_and_its_full_text() -> Outcome {
    let message = r#"{"reason":"compiler-message","message":{"message":"mismatched types é","level":"error","code":{"code":"E0308","explanation":null},"spans":[{"file_name":"src/a.rs","byte_start":1,"byte_end":2,"line_start":1,"is_primary":false},{"file_name":"src/functions.rs","byte_start":41,"byte_end":47,"line_start":3,"column_start":5,"is_primary":true,"text":[],"expansion":null}],"children":[],"rendered":"error[E0308]: mismatched\r\n --> src/functions.rs:3:5\r\n"}}"#;
    let found = report(&[message, FINISHED]);
    let [diagnostic] = found.diagnostics.as_slice() else {
        return Err("expected one diagnostic".into());
    };
    assert_eq!(diagnostic.level, Level::Error);
    assert_eq!(diagnostic.code.as_deref(), Some("E0308"));
    assert_eq!(diagnostic.message, "mismatched types é");
    assert_eq!(diagnostic.file.as_deref(), Some("src/functions.rs"));
    let place = diagnostic
        .place
        .map(|place| (place.start, place.end, place.line));
    assert_eq!(place, Some((41, 47, 3)));
    assert!(diagnostic.rendered.contains("\r\n"));
    Ok(())
}

#[test]
fn a_diagnostic_without_a_span_is_kept_and_unplaced() -> Outcome {
    let message = r#"{"reason":"compiler-message","message":{"message":"linking failed","level":"error","spans":[],"children":[]}}"#;
    let found = report(&[message]);
    let [diagnostic] = found.diagnostics.as_slice() else {
        return Err("a message without spans must still be reported".into());
    };
    assert!(diagnostic.place.is_none() && diagnostic.file.is_none());
    assert_eq!(diagnostic.rendered, "linking failed");
    Ok(())
}

fn linker(said: &str) -> String {
    [
        r#"{"reason":"compiler-message","message":{"message":"linker stdout: "#,
        said,
        r#"","level":"warning","code":{"code":"linker_messages"},"spans":[],"children":[]}}"#,
    ]
    .concat()
}

/// Nothing the linker says is taken for noise.
#[test]
fn whatever_the_linker_says_is_still_a_warning() {
    let notices = [
        "rust-lld: warning: unknown argument '-z'",
        "/usr/bin/ld: warning: missing .note.GNU-stack section",
        "Creating library liba.so",
    ];
    for said in notices {
        let found = report(&[&linker(said), FINISHED]);
        assert_eq!(found.diagnostics.len(), 1, "{said}");
    }
}

#[test]
fn secondary_spans_and_children_are_kept_with_their_own_places() -> Outcome {
    let message = r#"{"reason":"compiler-message","message":{"message":"mismatched types","level":"error","code":null,"spans":[{"file_name":"src/functions.rs","byte_start":41,"byte_end":47,"line_start":3,"is_primary":true,"label":"expected `i64`"},{"file_name":"src/types.rs","byte_start":5,"byte_end":9,"line_start":1,"is_primary":false,"label":"defined here"}],"children":[{"message":"consider a conversion","level":"help","spans":[{"file_name":"src/functions.rs","byte_start":41,"byte_end":47,"line_start":3,"is_primary":true,"label":null}],"children":[],"rendered":null}],"rendered":"error: mismatched types\n"}}"#;
    let found = report(&[message, FINISHED]);
    let [diagnostic] = found.diagnostics.as_slice() else {
        return Err("expected one diagnostic".into());
    };
    let [other] = diagnostic.secondary.as_slice() else {
        return Err("the secondary span was dropped".into());
    };
    assert_eq!(other.file, "src/types.rs");
    assert_eq!(other.label.as_deref(), Some("defined here"));
    assert_eq!(other.place.line, 1);
    let [help] = diagnostic.children.as_slice() else {
        return Err("the child was dropped".into());
    };
    assert_eq!(help.level, Level::Help);
    assert_eq!(help.message, "consider a conversion");
    assert_eq!(help.place.map(|place| place.start), Some(41));
    Ok(())
}

#[test]
fn a_build_is_identified_by_its_meaning_contract_profile_lockfile_and_environment() {
    let of = |semantic, contract, profile, lock: &str, environment: &str| {
        identity(semantic, contract, profile, lock.as_bytes(), environment)
    };
    let same = of(7, 3, Profile::Debug, "lock", "rustc 1");
    assert_eq!(same, of(7, 3, Profile::Debug, "lock", "rustc 1"));
    assert_ne!(same, of(8, 3, Profile::Debug, "lock", "rustc 1"), "meaning");
    assert_ne!(
        same,
        of(7, 4, Profile::Debug, "lock", "rustc 1"),
        "contract"
    );
    assert_ne!(
        same,
        of(7, 3, Profile::Release, "lock", "rustc 1"),
        "profile"
    );
    assert_ne!(
        same,
        of(7, 3, Profile::Debug, "other", "rustc 1"),
        "lockfile"
    );
    assert_ne!(same, of(7, 3, Profile::Debug, "lock", "rustc 2"), "tools");
}

fn scratch(name: &str) -> Made<std::path::PathBuf> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(name);
    match std::fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(root)
}

type Made<T> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn opening_a_store_discards_only_its_own_abandoned_staging() -> Outcome {
    let root = scratch("builder-unit-staging")?;
    let store = Store::open(&root)?;
    let staging = root.join("generations/77.tmp");
    let unknown = root.join("generations/9999.tmp");
    std::fs::create_dir_all(&staging)?;
    std::fs::create_dir_all(&unknown)?;
    std::fs::write(
        staging.join(crate::manifest::MARKER),
        "frameworks-staging 1\n",
    )?;
    {
        let _publishing = store.exclusive()?;
        Store::open(&root)?;
        assert!(
            staging.exists(),
            "a publication in progress lost its staging"
        );
        assert_eq!(store.next_number()?, 10_000, "staging keeps its number");
    }
    Store::open(&root)?;
    assert!(!staging.exists(), "an abandoned staging was kept");
    assert!(unknown.exists(), "an unmarked directory was removed");
    let marker = unknown.join(crate::manifest::MARKER);
    for invalid in [b"".as_slice(), b"frameworks-staging 2\n".as_slice()] {
        std::fs::write(&marker, invalid)?;
        let checked = Store::open(&root)?;
        assert!(
            checked
                .retained()
                .iter()
                .any(|entry| entry.ends_with("9999.tmp"))
        );
        assert_eq!(std::fs::read(&marker)?, invalid);
    }
    std::fs::write(&marker, crate::manifest::STAGING)?;
    std::fs::write(unknown.join("personal.txt"), b"keep")?;
    Store::open(&root)?;
    assert_eq!(std::fs::read(unknown.join("personal.txt"))?, b"keep");
    Ok(())
}

#[test]
fn a_process_that_failed_is_not_a_success_even_without_an_error_message() -> Outcome {
    let root = scratch("builder-unit-exit")?;
    std::fs::create_dir_all(&root)?;
    let mut command = std::process::Command::new("cargo");
    // Without a named manifest cargo finds the workspace's and may succeed.
    let failing = [
        "metadata",
        "--offline",
        "--manifest-path",
        "absent/Cargo.toml",
    ];
    command.args(failing).current_dir(&root);
    let ran = crate::run::run(command, &AtomicBool::new(false));
    let output = ran.map_err(|_| "cargo could not be run")?;
    assert!(
        !output.exited,
        "a cargo that failed counted as having exited cleanly"
    );
    assert!(!output.report.success);
    Ok(())
}

#[test]
fn an_engine_is_identified_by_its_bytes_and_must_be_4_8() -> Outcome {
    let root = scratch("builder-unit-engine")?;
    std::fs::create_dir_all(&root)?;
    let engine = |name: &str, says: &str| -> Made<std::path::PathBuf> {
        let file = root.join(name);
        let start = "fn main() {\n\
            let _ = std::io::Write::write_all(&mut std::io::stdout(), b\"";
        crate::fake::program(&file, &[start, says, "\\n\");\n}\n"].concat())?;
        Ok(file)
    };
    let idle = AtomicBool::new(false);
    let of = |path: &std::path::Path| Engine::capture(Some(path), &idle);
    let one = of(&engine("one", "4.8.stable.a")?).map_err(|_| "4.8 refused")?;
    let two = of(&engine("two", "4.8.stable.b")?).map_err(|_| "4.8 refused")?;
    assert_ne!(
        one.text(),
        two.text(),
        "another engine is another generation"
    );
    of(&engine("patch", "4.8.1.stable.c")?).map_err(|_| "a patch of 4.8 refused")?;
    for refused in [
        "4.7.stable",
        "4.80.stable",
        "14.8",
        "4.8",
        "4.8.rc1.official",
        "4.8.dev",
        "4.8.1.beta2",
        "4.8.stablest",
    ] {
        let old = engine("old", refused)?;
        assert!(of(&old).is_err(), "{refused} was accepted");
    }
    Ok(())
}

/// A denial that does not happen again has to say enough the first time.
#[test]
fn a_refused_change_of_a_file_says_what_and_where() -> Outcome {
    use std::os::unix::fs::PermissionsExt;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/builder-unit-denied");
    let folder = root.join("closed");
    fs::create_dir_all(&folder)?;
    let target = folder.join("held");
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755))?;
    fs::write(&target, b"old")?;
    // Its folder takes no change: it may be read, not replaced.
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o555))?;
    let refused = paths::replace(&target, &root, Some(b"old"), Some(b"new"));
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o755))?;
    let Err(error) = refused else {
        return Err("the held file was replaced; these tests do not run as root".into());
    };
    let said = error.to_string();
    for wanted in ["rename ", "held (file)", "os error"] {
        assert!(said.contains(wanted), "{wanted} is not said: {said}");
    }
    assert_eq!(fs::read(&target)?, b"old");
    Ok(())
}

/// A backslash is a letter of a name, so what holds one climbs out of nothing.
#[test]
fn a_name_does_not_lead_out_of_the_root() {
    let root = Path::new("/srv/project");
    for outside in ["../x", "a/../../x", "a/..", "/etc"] {
        assert!(paths::contained(root, outside).is_err(), "{outside}");
    }
    for name in ["a\\..\\..\\x", "..\\x", "\\etc", "a\\b"] {
        let inside = paths::contained(root, name);
        assert!(inside.is_ok_and(|path| path == root.join(name)), "{name}");
    }
}

/// What this system holds as one ordinary file name is taken as it is; what
/// leads elsewhere or cannot be shown is not.
#[test]
fn a_managed_name_is_refused_only_when_it_leads_elsewhere_or_cannot_be_shown() {
    for held in ["CON", "nul.txt", "a:b", "ends.", "ends ", "bin/COM1.so"] {
        assert!(paths::plain(Path::new(held)).is_ok(), "{held}");
    }
    for refused in ["", "..", "a/../b", "/etc", "a\nb", "bin/a\u{7}"] {
        assert!(paths::plain(Path::new(refused)).is_err(), "{refused:?}");
    }
}
