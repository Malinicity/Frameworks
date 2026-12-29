//! Dialogues that branch on a condition are written as `if` in the `match`.

use visual::graph::SymbolId;
use visual::semantic::{Act, Beat, Check, Content, Dialogue, Held, Offer, Symbols, Then};

fn say(text: &str, then: Then) -> Beat {
    Beat::Say {
        speaker: 1,
        text: text.into(),
        then,
    }
}

fn answer(text: &str, shown: Check) -> Offer {
    Offer {
        text: text.into(),
        disabled: None,
        shown: vec![shown],
        usable: vec![Check::Always],
        then: Then::End,
    }
}

/// The first visit says its lines, sets a flag and gives an item; any later
/// one says something else and offers what the flag allows.
fn gift() -> Symbols {
    let beats = vec![
        Beat::Branch {
            checks: vec![Check::Tag { key: 0.into() }],
            then: Then::Beat(4),
            otherwise: Then::Beat(1),
        },
        say("Take this.", Then::Beat(2)),
        Beat::Do {
            act: Act::AddTag(0.into()),
            then: Then::Beat(3),
        },
        Beat::Do {
            act: Act::GiveItem {
                key: 1.into(),
                count: 1,
            },
            then: Then::End,
        },
        say("You have it already.", Then::Beat(5)),
        Beat::Branch {
            checks: vec![Check::Item {
                key: 1.into(),
                at_least: 1,
            }],
            then: Then::Beat(6),
            otherwise: Then::End,
        },
        Beat::Offer {
            options: vec![
                answer("The secret.", Check::Tag { key: 2.into() }),
                answer("Goodbye.", Check::Always),
            ],
        },
    ];
    let mut symbols = Symbols::default();
    symbols.contents.push(Content {
        id: SymbolId::new(1),
        name: "Gift".into(),
        what: Held::Dialogue(Dialogue { beats }),
    });
    symbols
}

fn written(symbols: &Symbols) -> Option<String> {
    compiler::content(symbols).ok().flatten()
}

/// The runtime tests of `dialogue_core` compile this file and run it.
#[test]
fn what_the_runtime_tests_run_is_what_is_written() {
    let kept = include_str!("golden/branches.rs");
    assert_eq!(written(&gift()).as_deref(), Some(kept));
}

#[test]
fn a_branch_is_an_if_of_the_generated_match() -> Result<(), &'static str> {
    let text = written(&gift()).ok_or("nothing was written")?;
    for line in [
        "state = if cx.view.has_tag(0) { 8 } else { 2 };",
        "state = if cx.view.item_count(1) >= 1 { 12 } else { 14 };",
        "set.set(0, shown(cx.view.has_tag(2), true));",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
    Ok(())
}

#[test]
fn a_branch_to_one_place_asks_nothing() -> Result<(), &'static str> {
    let mut symbols = gift();
    let held = symbols.contents.first_mut().ok_or("no dialogue")?;
    let Held::Dialogue(dialogue) = &mut held.what else {
        return Err("no dialogue");
    };
    let first = dialogue.beats.first_mut().ok_or("no beat")?;
    *first = Beat::Branch {
        checks: vec![Check::Tag { key: 0.into() }],
        then: Then::Beat(1),
        otherwise: Then::Beat(1),
    };
    let text = written(&symbols).ok_or("nothing was written")?;
    assert!(!text.contains("has_tag(0)"), "{text}");
    assert!(text.contains("state = 2;"), "{text}");
    Ok(())
}
