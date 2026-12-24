//! What the generated code tells of where execution has been.

use super::support::*;
use compiler::{Input, compile};
use visual::graph::{Kind, Literal, Pin};

#[test]
fn each_node_execution_reaches_is_told_as_it_is_reached() -> Outcome {
    let mut fixture = Fixture::new(4)?;
    let mut f = fixture.function("said", vec![], vec![])?;
    let ret = fixture.returns(&mut f)?;
    let print = fixture.place_in(f.graph, Kind::Print)?;
    let text = fixture.literal_in(f.graph, Literal::Text("here".into()))?;
    fixture.connect_in(f.graph, (text, Pin::Value), (print, Pin::Message))?;
    fixture.connect_in(f.graph, (f.entry, Pin::Next), (print, Pin::Enter))?;
    fixture.connect_in(f.graph, (print, Pin::Next), (ret, Pin::Enter))?;
    let generated = compile(&Input::capture(&fixture.authoring, |_| None)?)?;
    let file = |path| {
        let found = generated.files.iter().find(|file| file.path == path);
        found.map(|file| file.text.as_str())
    };
    let functions = file("src/functions.rs").ok_or("functions.rs was not generated")?;
    // The function has no instance. Its entry is told before the print.
    let told: Vec<&str> = functions.split("crate::trace::passed(").skip(1).collect();
    assert_eq!(told.len(), 3, "{functions}");
    let none = |call: &&str| {
        call.split_once(';')
            .is_some_and(|(held, _)| held.ends_with(", 0)"))
    };
    assert!(told.iter().all(none), "{told:?}");
    // It shares its line with what follows, so no new line can be stopped at.
    let alone = |line: &str| line.trim().ends_with(", 0);") && line.contains("passed(");
    assert!(!functions.lines().any(alone), "{functions}");
    let first = functions.find("trace::passed(").ok_or("nothing is told")?;
    let said = functions
        .find("support::print(")
        .ok_or("nothing is printed")?;
    assert!(first < said, "{functions}");
    // Every call is one only a Debug build compiles.
    let gated = "#[cfg(debug_assertions)] crate::trace::passed(";
    assert_eq!(functions.matches(gated).count(), told.len(), "{functions}");
    Ok(())
}
