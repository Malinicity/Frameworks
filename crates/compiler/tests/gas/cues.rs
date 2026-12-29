//! The rows of the `Cue` table, which bind tags to scenes.

use crate::tables::{Said, add, text};
use crate::{with_abilities, written};
use visual::semantic::Symbols;

/// The abilities with a `Cue` table of `rows`: a name, a tag and a scene each.
fn with_cues(rows: &[(&str, &str, &str)]) -> Symbols {
    let mut symbols = with_abilities("Damage");
    let rows: Vec<(&str, Said)> = rows
        .iter()
        .map(|(name, tag, scene)| (*name, vec![("Tag", text(tag)), ("Scene", text(scene))]))
        .collect();
    let columns = [("Tag", text("")), ("Scene", text(""))];
    add(&mut symbols, 6, "Cue", &columns, &rows);
    symbols
}

#[test]
fn a_cue_row_hands_its_tag_and_scene_to_the_game() -> Result<(), Box<dyn std::error::Error>> {
    let source = written(&with_cues(&[
        ("Strike", "Event.Strike", "res://cues/strike.tscn"),
        ("Poison", "State.Poisoned", "uid://c4poison"),
    ]))?;
    let said = "    gas_godot::declare_cues(&[\n        (\"Event.Strike\", \"res://cues/strike.tscn\"),\n        (\"State.Poisoned\", \"uid://c4poison\"),\n    ]);\n";
    assert!(source.contains(said), "{source}");
    // A game without rows is written as before.
    assert_eq!(
        written(&with_cues(&[]))?,
        written(&with_abilities("Damage"))?
    );
    Ok(())
}

#[test]
fn a_wrong_cue_row_says_why() {
    let strike = "res://strike.tscn";
    let twice = [("a", "Event.Strike", strike), ("b", "Event.Strike", strike)];
    for (symbols, why) in [
        (with_cues(&[("a", "Nowhere", strike)]), "table of tags"),
        (with_cues(&[("a", "", strike)]), "table of tags"),
        (with_cues(&twice), "same tag"),
        (with_cues(&[("a", "Event.Strike", "")]), "res://"),
        (with_cues(&[("a", "Event.Strike", "strike.tscn")]), "res://"),
        (with_cues(&[("a", "Event.Strike", "res://a.png")]), "res://"),
    ] {
        let got = compiler::content(&symbols);
        assert!(matches!(got, Err(said) if said.contains(why)), "{why}");
    }
    // Rows with no rules beside them are refused, not left out.
    let mut alone = with_cues(&[("a", "Event.Strike", strike)]);
    alone.contents.retain(|held| &*held.name == "Cue");
    assert!(matches!(compiler::content(&alone), Err(why) if why.contains("table of tags")));
}

#[test]
fn a_structure_of_the_game_called_cue_is_left_alone() -> Result<(), Box<dyn std::error::Error>> {
    let mut own = with_abilities("Damage");
    let rows = [("first", Said::new())];
    add(&mut own, 6, "Cue", &[("Line", text(""))], &rows);
    assert_eq!(written(&own)?, written(&with_abilities("Damage"))?);
    Ok(())
}
