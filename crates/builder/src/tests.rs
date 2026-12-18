//! Reading what Cargo says: tolerant of what it adds, strict about what a
//! build needs as evidence.

use crate::json::{Json, parse};
use crate::report::{Level, Report};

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
        &artifact("frameworks_game", "cdylib", "a.dll"),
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
        &artifact("a_dependency", "cdylib", "dep.dll"),
        &artifact("frameworks_game", "rlib", "game.rlib"),
        &artifact("frameworks_game", "cdylib", "frameworks_game.dll"),
        FINISHED,
    ]);
    assert_eq!(
        found.library.as_deref().and_then(|path| path.to_str()),
        Some("frameworks_game.dll")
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
