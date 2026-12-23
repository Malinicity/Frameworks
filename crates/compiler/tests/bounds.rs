//! The bounds of the `Attribute` table: written as the rules of the set, and
//! refused when they say nothing or contradict each other.

mod tables;

use tables::{Said, add, seconds, text};
use visual::graph::Literal;
use visual::semantic::Symbols;

fn attributes(rows: &[(&str, Said<'_>)]) -> Symbols {
    let mut symbols = Symbols::default();
    add(
        &mut symbols,
        1,
        "Attribute",
        &[
            ("Base", seconds(0.0)),
            ("Meta", Literal::Boolean(false)),
            ("Clamp", Literal::Boolean(false)),
            ("Min", seconds(0.0)),
            ("Max", seconds(0.0)),
            ("MaxAttribute", text("")),
        ],
        rows,
    );
    symbols
}

fn clamped<'a>(mut said: Said<'a>) -> Said<'a> {
    said.push(("Clamp", Literal::Boolean(true)));
    said
}

fn pools() -> Symbols {
    attributes(&[
        (
            "Health",
            clamped(vec![
                ("Base", seconds(100.0)),
                ("MaxAttribute", text("MaxHealth")),
            ]),
        ),
        ("MaxHealth", vec![("Base", seconds(100.0))]),
        ("Energy", clamped(vec![("Max", seconds(6.0))])),
    ])
}

fn written(symbols: &Symbols) -> Result<String, Box<dyn std::error::Error>> {
    match compiler::content(symbols) {
        Ok(Some(source)) => Ok(source),
        Ok(None) => Err("nothing was written".into()),
        Err(refusal) => Err(refusal.to_string().into()),
    }
}

/// The `gas_core` tests compile and run this file too.
#[test]
fn bounds_are_written_to_the_byte() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(written(&pools())?, include_str!("golden/bounds.rs"));
    Ok(())
}

#[test]
fn a_wrong_bound_says_why() {
    let loose = vec![("Max", seconds(5.0))];
    let crossed = clamped(vec![("Min", seconds(2.0)), ("Max", seconds(1.0))]);
    let unknown = clamped(vec![("MaxAttribute", text("Nowhere"))]);
    let itself = clamped(vec![("MaxAttribute", text("Health"))]);
    for (said, why) in [
        (loose, "need Clamp on"),
        (crossed, "at least Min"),
        (unknown, "not in the table"),
        (itself, "lead back"),
    ] {
        let symbols = attributes(&[("Health", said)]);
        let refused = written(&symbols).map_err(|error| error.to_string());
        assert!(
            refused.as_ref().is_err_and(|error| error.contains(why)),
            "{why}: {refused:?}"
        );
    }
}
