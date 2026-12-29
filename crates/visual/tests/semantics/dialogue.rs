//! A dialogue is a list of beats that lead to each other: kept, checked and
//! changed whole, like the other contents.

use super::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::document::{decode, encode};
use visual::graph::SymbolId;
use visual::semantic::{
    Act, Answer, Beat, Check, Dialogue, Held, MAX_QUEUED_ACTIONS, Offer, Part, Then,
};

fn smith() -> Dialogue {
    let say = |speaker, text: &str, then| Beat::Say {
        speaker,
        text: text.into(),
        then,
    };
    let offer = |text: &str, shown, usable, then| Offer {
        text: text.into(),
        disabled: Some("Not now.".into()),
        shown: vec![shown],
        usable: vec![usable],
        then,
    };
    Dialogue {
        beats: vec![
            say(1, "Welcome to the forge.", Then::Beat(1)),
            Beat::Offer {
                options: vec![
                    offer(
                        "Trade.",
                        Check::Always,
                        Check::Item {
                            key: 0.into(),
                            at_least: 2,
                        },
                        Then::Beat(2),
                    ),
                    offer("Goodbye.", Check::Always, Check::Always, Then::End),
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
            say(1, "A fair trade.", Then::End),
        ],
    }
}

fn kept(fixture: &mut Fixture, what: Dialogue) -> Made<SymbolId> {
    let id = fixture.declare(&Refactor::CreateDialogue)?;
    let what = Box::new(Held::Dialogue(what));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    Ok(id)
}

#[test]
fn a_dialogue_is_kept_changed_and_undone_whole() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = kept(&mut fixture, smith())?;
    let symbols = fixture.authoring.symbols();
    let held = symbols.content(id).and_then(|held| held.dialogue());
    assert_eq!(held, Some(&smith()));
    fixture.undo()?;
    let symbols = fixture.authoring.symbols();
    let empty = symbols.content(id).and_then(|held| held.dialogue());
    assert_eq!(empty.map(|held| held.beats.len()), Some(0));
    Ok(())
}

#[test]
fn a_dialogue_survives_encoding_unchanged() -> Outcome {
    let mut fixture = Fixture::new()?;
    kept(&mut fixture, smith())?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    let again = decode(&text).map_err(|_| "the document did not decode")?;
    assert_eq!(again, data);
    assert_eq!(encode(&again).map_err(|_| "it did not encode again")?, text);
    Ok(())
}

#[test]
fn a_dialogue_that_cannot_be_run_is_refused_and_changes_nothing() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = kept(&mut fixture, smith())?;
    let before = fixture.authoring.symbols().clone();
    let mut wrong = Vec::new();
    let mut lost = smith();
    lost.beats[0] = Beat::Say {
        speaker: 1,
        text: "Hi".into(),
        then: Then::Beat(9),
    };
    wrong.push(lost);
    let mut empty = smith();
    empty.beats[1] = Beat::Offer {
        options: Vec::new(),
    };
    wrong.push(empty);
    let mut silent = smith();
    silent.beats[0] = Beat::Say {
        speaker: 1,
        text: "".into(),
        then: Then::End,
    };
    wrong.push(silent);
    let mut spare = smith();
    spare.beats[2] = Beat::Ask {
        into: 200,
        then: Then::End,
    };
    wrong.push(spare);
    let mut huge = smith();
    huge.beats[3] = Beat::Do {
        act: Act::GiveItem {
            key: 2.into(),
            count: 0,
        },
        then: Then::End,
    };
    wrong.push(huge);
    for what in wrong {
        let what = Box::new(Held::Dialogue(what));
        let refused = fixture.plan(&Refactor::SetContent { id, what });
        assert!(refused.is_err());
    }
    assert_eq!(*fixture.authoring.symbols(), before);
    Ok(())
}

#[test]
fn a_new_beat_is_led_into_by_the_one_that_ended() {
    let mut held = Dialogue { beats: Vec::new() };
    assert_eq!(held.add("say"), Some(0));
    assert_eq!(held.add("say"), Some(1));
    assert_eq!(held.add("offer"), Some(2));
    assert!(matches!(
        held.beats.first(),
        Some(Beat::Say {
            then: Then::Beat(1),
            ..
        })
    ));
    assert!(matches!(
        held.beats.get(1),
        Some(Beat::Say {
            then: Then::Beat(2),
            ..
        })
    ));
    // An offer names its ways out: what follows it in the list is not one of them.
    assert_eq!(held.add("say"), Some(3));
    let Some(Beat::Offer { options }) = held.beats.get(2) else {
        return;
    };
    assert_eq!(options.first().map(|offer| offer.then), Some(Then::End));
}

#[test]
fn removing_a_beat_sends_what_led_to_it_to_the_end_and_renumbers_the_rest() -> Outcome {
    let mut held = smith();
    held.remove(2);
    assert_eq!(held.beats.len(), 3);
    let Some(Beat::Offer { options }) = held.beats.get(1) else {
        return Err("no offer".into());
    };
    assert_eq!(options.first().map(|offer| offer.then), Some(Then::End));
    assert!(matches!(
        held.beats.get(2),
        Some(Beat::Say {
            then: Then::End,
            ..
        })
    ));
    // What led to a beat after the removed one is renumbered with it.
    let mut held = smith();
    held.remove(0);
    assert!(matches!(
        held.beats.get(1),
        Some(Beat::Do {
            then: Then::Beat(2),
            ..
        })
    ));
    assert_eq!(held.admit(), Ok(()));
    Ok(())
}

#[test]
fn a_beat_says_its_fields_and_takes_them_back_typed() -> Outcome {
    let mut held = smith();
    let line = held.beats.get_mut(0).ok_or("no beat")?;
    let shown: Vec<_> = line
        .fields()
        .iter()
        .map(|f| (f.label, f.value.clone()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Speaker", "1".into()),
            ("Text", "Welcome to the forge.".into()),
            ("Key", String::new()),
            ("Then", "1".into())
        ]
    );
    line.set(Part::Text, "Hello.")?;
    line.set(Part::Then, "end")?;
    assert_eq!(
        *line,
        Beat::Say {
            speaker: 1,
            text: "Hello.".into(),
            then: Then::End
        }
    );
    assert!(line.set(Part::Speaker, "many").is_err());
    assert!(line.set(Part::Then, "").is_err());
    let act = held.beats.get_mut(2).ok_or("no beat")?;
    act.set(Part::Act, "give")?;
    act.set(Part::Count, "3")?;
    assert_eq!(
        *act,
        Beat::Do {
            act: Act::GiveItem {
                key: 0.into(),
                count: 3
            },
            then: Then::Beat(3)
        }
    );
    act.set(Part::Act, "start")?;
    assert_eq!(
        *act,
        Beat::Do {
            act: Act::StartQuest(0.into()),
            then: Then::Beat(3)
        }
    );
    let offer = held.beats.get_mut(1).ok_or("no beat")?;
    offer.set(Part::Answer(0, Answer::Usable(0)), "quest")?;
    offer.set(Part::Answer(0, Answer::UsableValue(0)), "2")?;
    let Beat::Offer { options } = offer else {
        return Err("no offer".into());
    };
    assert_eq!(
        options.first().map(|o| o.usable.clone()),
        Some(vec![Check::Quest {
            key: 0.into(),
            state: 2
        }])
    );
    Ok(())
}

#[test]
fn a_quest_condition_is_named_by_the_state_it_waits_for() -> Outcome {
    let mut held = smith();
    let offer = held.beats.get_mut(1).ok_or("no beat")?;
    offer.set(Part::Answer(0, Answer::Usable(0)), "quest")?;
    offer.set(Part::Answer(0, Answer::UsableValue(0)), "active")?;
    let Beat::Offer { options } = &*offer else {
        return Err("no offer".into());
    };
    assert_eq!(
        options.first().map(|o| o.usable.clone()),
        Some(vec![Check::Quest {
            key: 0.into(),
            state: 2
        }])
    );
    let fields = offer.fields();
    let state = fields
        .iter()
        .find(|f| f.label == "State")
        .ok_or("the state is not named")?;
    assert_eq!(state.value, "active");
    assert!(state.choices.contains(&"completed"));
    assert!(
        offer
            .set(Part::Answer(0, Answer::UsableValue(0)), "asleep")
            .is_err()
    );
    Ok(())
}

fn pause() -> Dialogue {
    Dialogue {
        beats: vec![
            Beat::Wait {
                millis: 1500,
                then: Then::Beat(1),
            },
            Beat::Say {
                speaker: 1,
                text: "Back.".into(),
                then: Then::End,
            },
        ],
    }
}

#[test]
fn a_wait_survives_encoding_and_is_edited_like_any_beat() -> Outcome {
    let mut fixture = Fixture::new()?;
    kept(&mut fixture, pause())?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert_eq!(decode(&text).map_err(|_| "it did not decode")?, data);
    let mut held = pause();
    let wait = held.beats.first_mut().ok_or("no beat")?;
    wait.set(Part::Millis, "250")?;
    assert_eq!(
        wait.fields().first().map(|field| field.value.as_str()),
        Some("250")
    );
    assert!(wait.set(Part::Millis, "0").is_err());
    assert!(wait.set(Part::Millis, "3600001").is_err());
    assert_eq!(held.add("wait"), Some(2));
    assert!(held.admit().is_ok());
    Ok(())
}

#[test]
fn a_call_survives_encoding_and_names_its_dialogue_by_number() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = Dialogue {
        beats: vec![Beat::Call {
            dialogue: Some(SymbolId::new(1)),
            then: Then::End,
        }],
    };
    kept(&mut fixture, held.clone())?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert_eq!(decode(&text).map_err(|_| "it did not decode")?, data);
    let mut beat = held.beats.first().cloned().ok_or("no beat")?;
    beat.set(Part::Target, "3")?;
    assert_eq!(
        beat.fields().first().map(|field| field.value.as_str()),
        Some("3")
    );
    assert!(beat.set(Part::Target, "x").is_err());
    beat.set(Part::Target, "")?;
    assert_eq!(
        beat,
        Beat::Call {
            dialogue: None,
            then: Then::End
        }
    );
    Ok(())
}

#[test]
fn an_event_wait_survives_encoding_and_takes_its_key_typed() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = Dialogue {
        beats: vec![Beat::Event {
            key: 7,
            then: Then::End,
        }],
    };
    kept(&mut fixture, held.clone())?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert_eq!(decode(&text).map_err(|_| "it did not decode")?, data);
    let mut beat = held.beats.first().cloned().ok_or("no beat")?;
    beat.set(Part::Key, "9")?;
    assert_eq!(
        beat.fields().first().map(|field| field.value.as_str()),
        Some("9")
    );
    assert!(beat.set(Part::Key, "-1").is_err());
    Ok(())
}

fn say_then(then: Then) -> Beat {
    Beat::Say {
        speaker: 1,
        text: "Hm.".into(),
        then,
    }
}

fn act(then: Then) -> Beat {
    Beat::Do {
        act: Act::GiveItem {
            key: 2.into(),
            count: 1,
        },
        then,
    }
}

fn admitted(fixture: &mut Fixture, id: SymbolId, beats: Vec<Beat>) -> bool {
    let what = Box::new(Held::Dialogue(Dialogue { beats }));
    fixture.plan(&Refactor::SetContent { id, what }).is_ok()
}

#[test]
fn a_run_of_actions_cannot_lead_back_to_itself_but_a_line_may_close_a_loop() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = kept(&mut fixture, smith())?;
    let before = fixture.authoring.symbols().clone();
    // One action that returns to itself, and two that return to each other.
    assert!(!admitted(&mut fixture, id, vec![act(Then::Beat(0))]));
    assert!(!admitted(
        &mut fixture,
        id,
        vec![act(Then::Beat(1)), act(Then::Beat(0))]
    ));
    assert_eq!(*fixture.authoring.symbols(), before);
    // A line in the loop gives control back to the player at each turn.
    assert!(admitted(
        &mut fixture,
        id,
        vec![say_then(Then::Beat(1)), act(Then::Beat(0))]
    ));
    // So does an answer: the action it leads to goes back to it.
    let menu = Beat::Offer {
        options: vec![Offer {
            text: "Again.".into(),
            disabled: None,
            shown: vec![Check::Always],
            usable: vec![Check::Always],
            then: Then::Beat(1),
        }],
    };
    assert!(admitted(&mut fixture, id, vec![menu, act(Then::Beat(0))]));
    Ok(())
}

#[test]
fn a_run_of_actions_is_held_to_what_the_game_takes_at_once() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = kept(&mut fixture, smith())?;
    let chain = |length: usize| {
        let mut beats: Vec<Beat> = (1..length)
            .filter_map(|next| u32::try_from(next).ok())
            .map(|next| act(Then::Beat(next)))
            .collect();
        beats.push(act(Then::End));
        beats
    };
    assert!(admitted(&mut fixture, id, chain(MAX_QUEUED_ACTIONS)));
    assert!(!admitted(&mut fixture, id, chain(MAX_QUEUED_ACTIONS + 1)));
    Ok(())
}

fn trade(then: Then) -> Beat {
    Beat::Do {
        act: Act::Trade {
            key: 0.into(),
            count: 2,
            give: 2.into(),
            units: 1,
        },
        then,
    }
}

/// A trade is one act with what it takes and what it gives, edited by its own fields.
#[test]
fn a_trade_says_both_of_its_sides_and_refuses_zero() -> Outcome {
    let mut beat = trade(Then::Beat(1));
    let shown: Vec<_> = beat
        .fields()
        .iter()
        .map(|f| (f.label, f.value.clone()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Does", "trade".into()),
            ("Number", "0".into()),
            ("How many", "2".into()),
            ("Gives item", "2".into()),
            ("Gives how many", "1".into()),
            ("Then", "1".into()),
        ]
    );
    beat.set(Part::GiveKey, "1")?;
    beat.set(Part::GiveUnits, "3")?;
    assert!(beat.set(Part::GiveUnits, "0").is_err());
    assert!(beat.set(Part::Count, "0").is_err());
    assert_eq!(
        beat,
        Beat::Do {
            act: Act::Trade {
                key: 0.into(),
                count: 2,
                give: 1.into(),
                units: 3
            },
            then: Then::Beat(1)
        }
    );
    // Another kind of act has nothing to hand over.
    let mut other = act(Then::End);
    assert!(other.set(Part::GiveKey, "1").is_err());
    Ok(())
}

/// The schema that holds a trade is the newest; a document without one is still written in
/// the schema it needed, and an older schema may not say it.
#[test]
fn a_trade_makes_the_document_schema_eleven_and_an_older_one_cannot_hold_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    let with = kept(&mut fixture, smith())?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert!(text.starts_with("frameworks-document 11\n"), "{text}");
    assert!(text.contains("do trade 0 2 2 1 3\n"), "{text}");
    let older = text.replacen("frameworks-document 11", "frameworks-document 10", 1);
    assert!(decode(&older).is_err());
    // Without the trade the document is written as before.
    let what = Box::new(Held::Dialogue(Dialogue {
        beats: vec![say_then(Then::End)],
    }));
    fixture.plan_commit(&Refactor::SetContent { id: with, what })?;
    let data = fixture.authoring.snapshot().map_err(|e| e.message())?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    assert!(!text.starts_with("frameworks-document 11"), "{text}");
    Ok(())
}

#[test]
fn a_trade_is_alone_in_its_run_and_a_line_or_the_end_follows_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = kept(&mut fixture, smith())?;
    assert!(admitted(
        &mut fixture,
        id,
        vec![trade(Then::Beat(1)), say_then(Then::End)]
    ));
    assert!(admitted(&mut fixture, id, vec![trade(Then::End)]));
    // Another action before it, after it, or a counter in its run.
    assert!(!admitted(
        &mut fixture,
        id,
        vec![
            act(Then::Beat(1)),
            trade(Then::Beat(2)),
            say_then(Then::End)
        ]
    ));
    assert!(!admitted(
        &mut fixture,
        id,
        vec![
            trade(Then::Beat(1)),
            act(Then::Beat(2)),
            say_then(Then::End)
        ]
    ));
    let count = Beat::Do {
        act: Act::Count(0),
        then: Then::Beat(1),
    };
    assert!(!admitted(
        &mut fixture,
        id,
        vec![count, trade(Then::Beat(2)), say_then(Then::End)]
    ));
    // The beat after it is an offer and not a line.
    let offer = Beat::Offer {
        options: vec![Offer {
            text: "Yes.".into(),
            disabled: None,
            shown: vec![Check::Always],
            usable: vec![Check::Always],
            then: Then::End,
        }],
    };
    assert!(!admitted(
        &mut fixture,
        id,
        vec![trade(Then::Beat(1)), offer]
    ));
    // Nothing of it is a trade of nothing.
    let nothing = Beat::Do {
        act: Act::Trade {
            key: 0.into(),
            count: 0,
            give: 2.into(),
            units: 1,
        },
        then: Then::End,
    };
    assert!(!admitted(&mut fixture, id, vec![nothing]));
    Ok(())
}

#[test]
fn a_second_dialogue_takes_a_name_of_its_own() -> Outcome {
    let mut fixture = Fixture::numbered(9_301)?;
    let first = fixture.declare(&Refactor::CreateDialogue)?;
    let second = fixture.declare(&Refactor::CreateDialogue)?;
    let symbols = fixture.authoring.symbols();
    let name = |id| symbols.content(id).map(|held| &*held.name);
    assert_eq!(name(first), Some("Dialogue"));
    assert_eq!(name(second), Some("Dialogue_2"));
    Ok(())
}
