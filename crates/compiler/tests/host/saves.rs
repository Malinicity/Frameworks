//! What a saved record is read back by: the names of the objectives, the identity of every
//! point of a dialogue and the rows of `Moved`, none of which changes a signature.

use super::{rows_of, sample, tables, written};
use tables::{Said, add, text};
use visual::graph::SymbolId;
use visual::semantic::{Beat, Content, Dialogue, Held, Offer, Row, Symbols, Then};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn say(said: &str, then: Then) -> Beat {
    Beat::Say {
        speaker: 1,
        text: said.into(),
        then,
    }
}

/// The sample with the dialogue `Smith` of these beats.
fn talking(beats: Vec<Beat>) -> Symbols {
    let mut symbols = sample();
    symbols.contents.push(Content {
        id: SymbolId::new(700),
        name: "Smith".into(),
        what: Held::Dialogue(Dialogue { beats }),
    });
    symbols
}

fn with_moved(mut symbols: Symbols, rows: &[(&str, [&str; 3])]) -> Symbols {
    let rows: Vec<(&str, Said)> = rows
        .iter()
        .map(|(row, [class, old, new])| {
            let said = vec![
                ("Class", text(class)),
                ("Old", text(old)),
                ("New", text(new)),
            ];
            (*row, said)
        })
        .collect();
    add(
        &mut symbols,
        20,
        "Moved",
        &[("Class", text("")), ("Old", text("")), ("New", text(""))],
        &rows,
    );
    symbols
}

/// The identities the source gives the points of `Smith`, by state.
fn points(source: &str) -> Result<Vec<(u32, String)>, Box<dyn std::error::Error>> {
    let (_, rest) = source.split_once("SMITH => &[").ok_or("no points")?;
    let (found, _) = rest.split_once("],\n").ok_or("no end")?;
    let mut points = Vec::new();
    for entry in found.split("(dialogue_core::StateId(").skip(1) {
        let (state, rest) = entry.split_once("), ").ok_or("no state")?;
        let (identity, _) = rest.split_once(')').ok_or("no identity")?;
        points.push((state.parse()?, identity.to_owned()));
    }
    Ok(points)
}

fn identities(beats: Vec<Beat>) -> Result<Vec<(u32, String)>, Box<dyn std::error::Error>> {
    points(&written(&talking(beats))?)
}

#[test]
fn the_objectives_of_each_quest_are_named_in_the_order_of_their_rows() -> Outcome {
    let mut symbols = sample();
    rows_of(&mut symbols, "Objective", |rows| {
        if let Some(row) = rows.first().cloned() {
            rows.insert(
                0,
                Row {
                    name: "first".into(),
                    value: row.value,
                },
            );
        }
    });
    let source = written(&symbols)?;
    let line = ".with_objective_names(&[(GATHER, &[\"first\", \"a\"])])\n    .ok()?;";
    assert!(source.contains(line), "{source}");
    Ok(())
}

#[test]
fn a_point_keeps_its_identity_when_beats_are_added_and_moved() -> Outcome {
    let offer = Beat::Offer {
        options: vec![Offer {
            text: "Bye.".into(),
            disabled: None,
            shown: vec![visual::semantic::Check::Always],
            usable: vec![visual::semantic::Check::Always],
            then: Then::End,
        }],
    };
    let before = identities(vec![
        say("Hello.", Then::Beat(1)),
        say("Hello.", Then::Beat(2)),
        offer.clone(),
    ])?;
    let after = identities(vec![
        say("Psst.", Then::Beat(1)),
        offer,
        say("Hello.", Then::Beat(3)),
        say("Hello.", Then::End),
    ])?;
    let states = |points: &[(u32, String)]| points.iter().map(|point| point.0).collect::<Vec<_>>();
    assert_eq!(states(&before), [0, 2, 4]);
    assert_eq!(states(&after), [0, 2, 4, 6]);
    let of = |points: &[(u32, String)], state| {
        points
            .iter()
            .find(|point| point.0 == state)
            .map(|point| point.1.clone())
    };
    assert_eq!(of(&before, 4), of(&after, 2), "the offer moved");
    assert_eq!(of(&before, 0), of(&after, 4), "the first of two alike");
    assert_eq!(of(&before, 2), of(&after, 6), "the second of two alike");
    assert_ne!(of(&before, 0), of(&before, 2));
    assert!(
        !before
            .iter()
            .any(|(_, id)| Some(id) == of(&after, 0).as_ref())
    );
    // Released games hold these values in their saves.
    assert_eq!(of(&before, 0).as_deref(), Some("0x9de23636b20bc193"));
    Ok(())
}

#[test]
fn moved_rows_reach_the_cores_and_change_no_signature() -> Outcome {
    let plain = talking(vec![say("Hello.", Then::End)]);
    let moved = with_moved(
        plain.clone(),
        &[
            ("a", ["Item", "blade", "steel"]),
            ("b", ["Item", "steel", "sword"]),
            ("c", ["Item", "junk", ""]),
            ("d", ["Slot", "fist", "hand"]),
            ("e", ["Quest", "collect", "gather"]),
            ("f", ["Objective", "look", "a"]),
            ("g", ["Level", "renown", "fame"]),
            ("h", ["Dialogue", "Blacksmith", "Smith"]),
        ],
    );
    let (before, after) = (written(&plain)?, written(&moved)?);
    for line in [
        ".with_moved_items(&[(\"blade\", \"steel\"), (\"steel\", \"sword\"), (\"junk\", \"\")])",
        ".with_moved_slots(&[(\"fist\", \"hand\")]));",
        ".with_moved_quests(&[(\"collect\", \"gather\")])",
        ".with_moved_objectives(&[(\"look\", \"a\")])",
        ".with_moved_levels(&[(\"renown\", \"fame\")]);",
        "fn moved(&self) -> &[(&str, &str)] {\n        &[(\"Blacksmith\", \"Smith\")]",
    ] {
        assert!(after.contains(line), "{line}\n{after}");
    }
    assert!(!before.contains("with_moved") && !before.contains("fn moved"));
    let signed = |source: &str| -> Vec<String> {
        source
            .split("0x")
            .zip(source.split("0x").skip(1))
            .filter(|(before, _)| {
                before.ends_with("with_schema(") || before.ends_with("memory_schema: ")
            })
            .filter_map(|(_, after)| after.get(..16).map(str::to_owned))
            .collect()
    };
    assert_eq!(signed(&before).len(), 3);
    assert_eq!(signed(&before), signed(&after));
    Ok(())
}

#[test]
fn a_moved_row_that_would_not_do_what_it_says_is_refused() {
    for (rows, word) in [
        (&[["Thing", "a", "b"]][..], "The Class of a moved row"),
        (&[["Item", "", "sword"]][..], "needs the old name"),
        (&[["Item", "herb", "sword"]][..], "still has"),
        (&[["Item", "blade", "shield"]][..], "does not have"),
        (
            &[["Item", "a", "b"], ["Item", "b", "a"]][..],
            "does not have",
        ),
        (
            &[["Item", "a", "sword"], ["Item", "a", "herb"]][..],
            "one old name",
        ),
        (
            &[["Quest", "a", "gather"], ["Quest", "b", "gather"]][..],
            "into one",
        ),
    ] {
        let rows: Vec<(&str, [&str; 3])> =
            ["x", "y"].into_iter().zip(rows.iter().copied()).collect();
        let refused = compiler::content(&with_moved(sample(), &rows));
        assert!(
            matches!(refused, Err(why) if why.contains(word)),
            "{word}: {refused:?}"
        );
    }
    // Two items may become one: their stacks stay apart.
    let joined = [("x", ["Item", "a", "sword"]), ("y", ["Item", "b", "sword"])];
    assert!(compiler::content(&with_moved(sample(), &joined)).is_ok());
}

/// Numbers handed to a conversation are checked against every dialogue that
/// shares its slots, so the library says which ones each calls.
#[test]
fn the_library_names_the_dialogues_each_one_calls() -> Outcome {
    let call = Beat::Call {
        dialogue: Some(SymbolId::new(700)),
        then: Then::End,
    };
    let mut symbols = talking(vec![say("Inside.", Then::End)]);
    symbols.contents.push(Content {
        id: SymbolId::new(701),
        name: "Outer".into(),
        what: Held::Dialogue(Dialogue { beats: vec![call] }),
    });
    let source = written(&symbols)?;
    let calls = "fn calls(&self, id: dialogue_core::DialogueId) -> &[dialogue_core::DialogueId] {";
    assert!(source.contains(calls), "{source}");
    assert!(source.contains("OUTER => &[SMITH],"), "{source}");
    let alone = written(&talking(vec![say("Inside.", Then::End)]))?;
    assert!(!alone.contains("fn calls("), "{alone}");
    Ok(())
}
