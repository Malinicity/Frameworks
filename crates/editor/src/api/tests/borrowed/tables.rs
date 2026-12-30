//! A table that is refused, over the machine interface.

use super::{Outcome, blank, edited, fs, project, save};

#[test]
fn a_table_without_a_structure_says_what_is_missing() -> Outcome {
    let scratch = project()?;
    fs::remove_file(scratch.file("torn.fwdoc"))?;
    save(&scratch, "hall.fwdoc", &blank(0xA)?)?;
    let refused = edited(&scratch, r#"{"op":"add_symbol","sort":"table"}"#);
    let why = refused
        .err()
        .map_or_else(String::new, |held| held.to_string());
    assert!(why.contains("name it in `owner`"), "{why}");
    Ok(())
}
