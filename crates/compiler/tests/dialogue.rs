//! Dialogues are written as the state machines of the dialogue core.

use visual::graph::SymbolId;
use visual::semantic::{Act, Beat, Check, Content, Dialogue, Held, Offer, Symbols, Then};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn say(speaker: u16, text: &str, then: Then) -> Beat {
    Beat::Say {
        speaker,
        text: text.into(),
        then,
    }
}

fn offer(text: &str, disabled: Option<&str>, usable: Check, then: Then) -> Offer {
    Offer {
        text: text.into(),
        disabled: disabled.map(Into::into),
        shown: vec![Check::Always],
        usable: vec![usable],
        then,
    }
}

/// The smith of the sample: a greeting, a menu, a trade and a goodbye.
fn smith() -> Dialogue {
    Dialogue {
        beats: vec![
            say(1, "Welcome to the forge.", Then::Beat(1)),
            Beat::Offer {
                options: vec![
                    offer(
                        "Trade two herbs for a potion.",
                        Some("You need two herbs."),
                        Check::Item {
                            key: 0.into(),
                            at_least: 2,
                        },
                        Then::Beat(2),
                    ),
                    offer("Ask about wolves.", None, Check::Always, Then::Beat(4)),
                    offer("Goodbye.", None, Check::Always, Then::End),
                ],
            },
            Beat::Do {
                act: Act::Trade {
                    key: 0.into(),
                    count: 2,
                    give: 2.into(),
                    units: 1,
                },
                then: Then::Beat(3),
            },
            say(1, "A fair trade.", Then::Beat(1)),
            Beat::Do {
                act: Act::QuestEvent(101.into()),
                then: Then::Beat(5),
            },
            say(1, "Wolves hunt at night.", Then::Beat(1)),
        ],
    }
}

fn greeter() -> Dialogue {
    Dialogue {
        beats: vec![
            say(2, "What is your name?", Then::Beat(1)),
            Beat::Ask {
                into: 0,
                then: Then::Beat(2),
            },
            say(2, "Well met, {0}.", Then::End),
        ],
    }
}

/// The dialogues by their names, each with the identity its name has in `calls`.
fn symbols_by_id(held: Vec<(&str, Dialogue)>) -> Symbols {
    let mut symbols = Symbols::default();
    for (name, what) in held {
        let id = if name == "Outer" { 1 } else { 2 };
        symbols.contents.push(Content {
            id: SymbolId::new(id),
            name: name.into(),
            what: Held::Dialogue(what),
        });
    }
    symbols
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

#[test]
fn a_document_without_dialogues_writes_nothing() {
    assert_eq!(written(&Symbols::default()), None);
}

#[test]
fn each_dialogue_is_numbered_in_order_and_served_by_its_number() -> Outcome {
    let text = written(&symbols(vec![("Smith", smith()), ("Greeter", greeter())]));
    let text = text.ok_or("nothing was written")?;
    for wanted in [
        "pub const SMITH: DialogueId = DialogueId(0);",
        "pub const GREETER: DialogueId = DialogueId(1);",
        "pub const SMITH_STATES: usize = 13;",
        "pub const GREETER_STATES: usize = 7;",
        "impl Library for Dialogues {",
        "SMITH => Some(&Smith as &dyn Script),",
        "Well met, ",
        "VarId::Session(0)",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
    Ok(())
}

#[test]
fn what_a_dialogue_says_is_kept_in_tables_and_only_the_transitions_are_matched() -> Outcome {
    let text = written(&symbols(vec![("Smith", smith())]));
    let text = text.ok_or("nothing was written")?;
    assert!(text.contains("static "));
    let matched = text.split("fn advance").nth(1).ok_or("no advance")?;
    for said in [
        "Welcome to the forge.",
        "A fair trade.",
        "You need two herbs.",
    ] {
        assert!(!matched.contains(said), "{said} is in the match");
    }
    Ok(())
}

#[test]
fn the_same_dialogue_is_written_the_same_and_another_is_not() {
    let one = written(&symbols(vec![("Smith", smith())]));
    let again = written(&symbols(vec![("Smith", smith())]));
    let mut changed = smith();
    changed.beats[0] = say(1, "Welcome.", Then::Beat(1));
    let other = written(&symbols(vec![("Smith", changed)]));
    assert_eq!(one, again);
    assert_ne!(one, other);
}

/// The sample game runs what the compiler writes from the document the editor saved.
#[test]
fn the_sample_game_runs_what_the_compiler_writes() -> Outcome {
    let Ok(document) =
        visual::document::decode(include_str!("../../../examples/action_sample/smith.fwdoc"))
    else {
        return Err("the sample document does not decode".into());
    };
    let written = written(&document.symbols);
    let kept = include_str!("../../../examples/action_sample/generated/content.rs");
    assert_eq!(written.as_deref(), Some(kept));
    Ok(())
}

fn written(symbols: &Symbols) -> Option<String> {
    compiler::content(symbols).ok().flatten()
}

/// A dialogue that asks a name, counts the visit for good and shows both.
fn counter() -> Dialogue {
    Dialogue {
        beats: vec![
            say(2, "What is your name?", Then::Beat(1)),
            Beat::Ask {
                into: 0,
                then: Then::Beat(2),
            },
            Beat::Do {
                act: Act::Count(0),
                then: Then::Beat(3),
            },
            say(2, "Well met, {0}. Visit {#0}.", Then::End),
        ],
    }
}

#[test]
fn a_dialogue_can_count_a_number_the_game_keeps_for_good() -> Outcome {
    let held = symbols(vec![("Greeter", counter())]);
    let source = written(&held).ok_or("nothing was written")?;
    for line in [
        "cx.memory.declare(0, Value::Int(0))",
        "seen.checked_add(1)",
        "cx.memory.set(0, Value::Int(next))",
        "DialogueError::CounterOverflow",
        "Segment::Variable(VarId::Session(0))",
        "Segment::Variable(VarId::Persistent(0))",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    assert_eq!(counter().kept(), 1);
    Ok(())
}

#[test]
fn a_wait_suspends_the_conversation_and_goes_on_when_told() -> Outcome {
    let held = symbols(vec![(
        "Pause",
        Dialogue {
            beats: vec![
                Beat::Wait {
                    millis: 1500,
                    then: Then::Beat(1),
                },
                say(1, "Back.", Then::End),
            ],
        },
    )]);
    let source = written(&held).ok_or("nothing was written")?;
    for line in [
        "Step::Prompt(Prompt::Wait(1.5_f32))",
        "Input::Continue => {",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

fn calls(target: u32) -> Vec<(&'static str, Dialogue)> {
    vec![
        (
            "Outer",
            Dialogue {
                beats: vec![
                    Beat::Call {
                        dialogue: Some(SymbolId::new(target)),
                        then: Then::Beat(1),
                    },
                    say(1, "Back.", Then::End),
                ],
            },
        ),
        (
            "Inner",
            Dialogue {
                beats: vec![say(1, "Inside.", Then::End)],
            },
        ),
    ]
}

#[test]
fn a_call_runs_another_dialogue_and_comes_back_to_the_next_beat() -> Outcome {
    let source = written(&symbols(calls(2))).ok_or("nothing was written")?;
    for line in [
        "return Step::Call {",
        "dialogue: DialogueId(1),",
        "cx.session.goto(StateId(2));",
        "=> return Step::Return,",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

#[test]
fn a_call_keeps_its_target_when_the_dialogues_change_places() -> Outcome {
    let mut held = calls(2);
    held.reverse();
    let source = written(&symbols_by_id(held)).ok_or("nothing was written")?;
    assert!(source.contains("dialogue: DialogueId(0),"), "{source}");
    Ok(())
}

#[test]
fn a_call_to_a_dialogue_that_is_not_there_is_refused() -> Outcome {
    let refused = compiler::content(&symbols(calls(7)));
    assert_eq!(
        refused.err(),
        Some("A dialogue calls one that is not in the document")
    );
    Ok(())
}

#[test]
fn an_event_wait_suspends_until_the_game_names_the_event() -> Outcome {
    let held = symbols(vec![(
        "Gate",
        Dialogue {
            beats: vec![
                Beat::Event {
                    key: 7,
                    then: Then::Beat(1),
                },
                say(1, "Open.", Then::End),
            ],
        },
    )]);
    let source = written(&held).ok_or("nothing was written")?;
    for line in ["Step::Prompt(Prompt::WaitEvent(7))", "Input::Continue => {"] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

#[test]
fn a_line_can_pause_speed_up_and_name_an_effect_or_an_entry() -> Outcome {
    let held = symbols(vec![(
        "Rich",
        Dialogue {
            beats: vec![say(
                1,
                "Wait.{pause 0.5} {speed 30}Go {effect 2}now{effect 0} {glossary 5}{bogus 1}{pause -1}",
                Then::End,
            )],
        },
    )]);
    let source = written(&held).ok_or("nothing was written")?;
    for part in [
        "Segment::Plain(\"Wait.\")",
        "Segment::Pause(0.5_f32)",
        "Segment::Speed(30_f32)",
        "Segment::Effect(2)",
        "Segment::Effect(0)",
        "Segment::Glossary(5)",
        "Segment::Plain(\"{bogus 1}{pause -1}\")",
    ] {
        assert!(source.contains(part), "{part}\n{source}");
    }
    assert!(!source.contains("VarId"), "no variable is used\n{source}");
    Ok(())
}

#[test]
fn what_is_written_bounds_its_turn_and_can_rebuild_its_prompt() -> Outcome {
    let held = symbols(vec![("Greeter", counter()), ("Smith", smith())]);
    let source = written(&held).ok_or("nothing was written")?;
    for line in [
        "assert!(64 == dialogue_core::run::MAX_ACTIONS)",
        "cx.next_transition()",
        "DialogueError::StepBudget",
        "DialogueError::ActionLimit",
        "DialogueError::UnexpectedInput",
        "cx.presenting(StateId(",
        "fn restore_prompt(",
        "ChoiceSet::restored(",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

fn does(act: Act, then: u32) -> Beat {
    Beat::Do {
        act,
        then: Then::Beat(then),
    }
}

fn calls_then(target: u32, then: u32) -> Beat {
    Beat::Call {
        dialogue: Some(SymbolId::new(target)),
        then: Then::Beat(then),
    }
}

/// Every kind of prompt, with actions, a counter and calls two deep.
fn turns() -> Symbols {
    let carried = |key: u32| Check::Item {
        key: key.into(),
        at_least: 1,
    };
    let hidden = Offer {
        shown: vec![carried(0)],
        ..offer("Show the map.", None, Check::Always, Then::End)
    };
    let gray = offer("Pay.", Some("No coin."), carried(1), Then::End);
    let outer = vec![
        say(1, "Start.", Then::Beat(1)),
        does(Act::AddTag(3.into()), 2),
        say(1, "After.", Then::Beat(3)),
        Beat::Ask {
            into: 0,
            then: Then::Beat(4),
        },
        Beat::Wait {
            millis: 1500,
            then: Then::Beat(5),
        },
        Beat::Event {
            key: 7,
            then: Then::Beat(6),
        },
        Beat::Offer {
            options: vec![
                hidden,
                gray,
                offer("Go in.", None, Check::Always, Then::Beat(7)),
            ],
        },
        does(Act::PlayCue(1.into()), 8),
        calls_then(2, 9),
        say(1, "Back, {0}. Visit {#0}.", Then::End),
    ];
    let inner = vec![
        does(Act::Count(0), 1),
        does(Act::SendEvent(2.into()), 2),
        calls_then(3, 3),
        say(2, "Inside.", Then::End),
    ];
    let deep = vec![Beat::Do {
        act: Act::SendEvent(5.into()),
        then: Then::End,
    }];
    let named = |beats| Dialogue { beats };
    symbols(vec![
        ("Turns", named(outer)),
        ("Inner", named(inner)),
        ("Deep", named(deep)),
    ])
}

/// The runtime tests of `dialogue_core` compile this file and run it.
#[test]
fn what_the_runtime_tests_run_is_what_is_written() {
    let kept = include_str!("golden/turns.rs");
    assert_eq!(written(&turns()).as_deref(), Some(kept));
}

/// The hash that a save is checked against takes in what is said: a line or an option that
/// changes alone, with the same states, changes it.
#[test]
fn the_hash_of_a_dialogue_follows_the_text_of_its_lines_and_options() {
    let hash = |symbols: &Symbols| {
        written(symbols).and_then(|text| {
            let at = text.find("fn hash(&self) -> u64 {\n        0x")?;
            text.get(at..at + 60).map(String::from)
        })
    };
    let base = hash(&symbols(vec![("Smith", smith())]));
    assert!(base.is_some());
    let mut line = smith();
    line.beats[0] = say(1, "Welcome, friend.", Then::Beat(1));
    assert_ne!(base, hash(&symbols(vec![("Smith", line)])));
    let mut option = smith();
    if let Beat::Offer { options } = &mut option.beats[1] {
        options[2].text = "Farewell.".into();
    }
    assert_ne!(base, hash(&symbols(vec![("Smith", option)])));
    assert_eq!(base, hash(&symbols(vec![("Smith", smith())])));
}
