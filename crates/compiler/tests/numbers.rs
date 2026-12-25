//! The numbers a conversation keeps for itself: set or added by an action and read by a
//! condition.

use visual::document::{SCHEMA_VERSION, decode, encode};
use visual::graph::SymbolId;
use visual::semantic::{Act, Beat, Check, Content, Dialogue, Held, Offer, Part, Symbols, Then};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn say(text: &str, then: Then) -> Beat {
    Beat::Say {
        speaker: 1,
        text: text.into(),
        then,
    }
}

fn does(act: Act, then: u32) -> Beat {
    Beat::Do {
        act,
        then: Then::Beat(then),
    }
}

/// Sets a number, adds to it, shows it and lets it decide a branch and an answer.
fn tally() -> Dialogue {
    let five = Check::Number {
        key: 1,
        at_least: 5,
    };
    Dialogue {
        beats: vec![
            does(Act::SetNumber { key: 1, count: 3 }, 1),
            does(Act::AddNumber { key: 1, count: 2 }, 2),
            Beat::Branch {
                check: five,
                then: Then::Beat(3),
                otherwise: Then::End,
            },
            say("You have {1}.", Then::Beat(4)),
            Beat::Offer {
                options: vec![Offer {
                    text: "Spend.".into(),
                    disabled: Some("Too few.".into()),
                    shown: Check::Always,
                    usable: Check::Number {
                        key: 1,
                        at_least: 6,
                    },
                    then: Then::End,
                }],
            },
        ],
    }
}

fn symbols(held: Vec<(&str, Dialogue)>) -> Symbols {
    let mut symbols = Symbols::default();
    for (at, (name, what)) in (1..).zip(held) {
        symbols.contents.push(Content {
            id: SymbolId::new(at),
            name: name.into(),
            what: Held::Dialogue(what),
        });
    }
    symbols
}

fn asks(into: u8) -> Beat {
    Beat::Ask {
        into,
        then: Then::End,
    }
}

fn calls(target: u32) -> Beat {
    Beat::Call {
        dialogue: Some(SymbolId::new(target)),
        then: Then::End,
    }
}

/// The runtime tests of `dialogue_core` compile this file and run it.
#[test]
fn what_the_runtime_tests_run_is_what_is_written() -> Outcome {
    let written = compiler::content(&symbols(vec![("Tally", tally())]))?;
    let kept = include_str!("golden/numbers.rs");
    assert_eq!(written.as_deref(), Some(kept));
    Ok(())
}

#[test]
fn a_slot_used_as_text_and_as_number_is_refused_wherever_one_session_reaches_both() -> Outcome {
    let refused = |held| compiler::content(&symbols(held)).err();
    let wanted = Some(
        "A conversation uses one slot as typed text and as a number; give the number another slot",
    );
    let both = Dialogue {
        beats: vec![does(Act::SetNumber { key: 0, count: 1 }, 1), asks(0)],
    };
    assert_eq!(refused(vec![("Both", both)]), wanted);
    // The caller and the dialogue it calls share the session.
    let asker = Dialogue {
        beats: vec![asks(1)],
    };
    let caller = Dialogue {
        beats: vec![does(Act::AddNumber { key: 1, count: 1 }, 1), calls(2)],
    };
    assert_eq!(
        refused(vec![("Caller", caller.clone()), ("Asker", asker)]),
        wanted
    );
    // Conversations that never share a session may each use the slot their way.
    let alone = vec![
        ("Tally", tally()),
        (
            "Asker",
            Dialogue {
                beats: vec![asks(1)],
            },
        ),
    ];
    assert_eq!(refused(alone), None);
    Ok(())
}

#[test]
fn numbers_are_edited_bounded_and_kept_in_the_document() -> Outcome {
    let mut beat = does(Act::StartQuest(0), 0);
    beat.set(Part::Act, "set")?;
    beat.set(Part::Count, "0")?;
    assert_eq!(beat, does(Act::SetNumber { key: 0, count: 0 }, 0));
    assert!(beat.set(Part::Key, "10").is_err());
    beat.set(Part::Act, "add")?;
    assert_eq!(beat, does(Act::AddNumber { key: 0, count: 1 }, 0));
    assert!(beat.set(Part::Count, "0").is_err());
    let mut branch = Beat::Branch {
        check: Check::Tag { key: 12 },
        then: Then::End,
        otherwise: Then::End,
    };
    assert!(branch.set(Part::If, "number").is_err());
    branch.set(Part::IfKey, "2")?;
    branch.set(Part::If, "number")?;
    let outside = Dialogue {
        beats: vec![does(Act::SetNumber { key: 10, count: 1 }, 0)],
    };
    assert!(outside.admit().is_err());
    assert!(tally().admit().is_ok());

    let text = include_str!("../../../examples/action_sample/smith.fwdoc");
    let mut document = decode(text).map_err(|_| "the sample does not decode")?;
    let before = document.schema();
    let kept = encode(&document).map_err(|_| "the sample does not encode")?;
    assert_eq!(kept, text.replace("\r\n", "\n"));
    let id = SymbolId::new(document.next_symbol);
    document.next_symbol += 1;
    document.symbols.contents.push(Content {
        id,
        name: "Tally".into(),
        what: Held::Dialogue(tally()),
    });
    assert_eq!(document.schema(), SCHEMA_VERSION);
    assert!(before < SCHEMA_VERSION);
    let written = encode(&document).map_err(|_| "it does not encode")?;
    let read = decode(&written).map_err(|_| "it does not decode")?;
    let held = read.symbols.content(id);
    assert_eq!(held.and_then(|held| held.dialogue()), Some(&tally()));
    Ok(())
}
