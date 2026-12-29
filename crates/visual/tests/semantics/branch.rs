//! The branch of a dialogue and the condition that holds a tag: kept in the
//! document, checked and edited as fields.

use super::support::{Fixture, Outcome};
use visual::authoring::Refactor;
use visual::document::{decode, encode};
use visual::semantic::{
    Act, Beat, Check, ContentError, Dialogue, Held, Offer, Part, RowRef, StateTree, Then, TreeState,
};

fn say(text: &str, then: Then) -> Beat {
    Beat::Say {
        speaker: 1,
        text: text.into(),
        then,
    }
}

fn branch(check: Check, then: Then, otherwise: Then) -> Beat {
    Beat::Branch {
        checks: vec![check],
        then,
        otherwise,
    }
}

const FLAG: Check = Check::Tag {
    key: RowRef::Number(0),
};

fn gift() -> Dialogue {
    Dialogue {
        beats: vec![
            branch(FLAG, Then::Beat(2), Then::Beat(1)),
            say("Take this.", Then::End),
            say("You have it.", Then::End),
        ],
    }
}

fn kept(fixture: &mut Fixture, what: Dialogue) -> bool {
    let Ok(id) = fixture.declare(&Refactor::CreateDialogue) else {
        return false;
    };
    let what = Box::new(Held::Dialogue(what));
    fixture
        .plan_commit(&Refactor::SetContent { id, what })
        .is_ok()
}

fn written(what: Dialogue) -> Result<String, &'static str> {
    let mut fixture = Fixture::new().map_err(|_| "no fixture")?;
    if !kept(&mut fixture, what) {
        return Err("refused");
    }
    let data = fixture.authoring.snapshot().map_err(|_| "no snapshot")?;
    let text = encode(&data).map_err(|_| "the document did not encode")?;
    let again = decode(&text).map_err(|_| "the document did not decode")?;
    if again != data || encode(&again).map_err(|_| "it did not encode again")? != text {
        return Err("it changed on the way");
    }
    Ok(text)
}

#[test]
fn a_branch_survives_the_document_and_only_schema_fourteen_holds_it() -> Outcome {
    let text = written(gift())?;
    assert!(text.starts_with("frameworks-document 14\n"), "{text}");
    assert!(text.contains("branch tag 0 0 2 1\n"), "{text}");
    let older = text.replacen("frameworks-document 14", "frameworks-document 13", 1);
    assert!(decode(&older).is_err());
    Ok(())
}

#[test]
fn an_answer_that_asks_a_tag_needs_the_same_schema() -> Outcome {
    let offer = Offer {
        text: "Ask.".into(),
        disabled: None,
        shown: vec![Check::Always],
        usable: vec![Check::Tag { key: 3.into() }],
        then: Then::End,
    };
    let text = written(Dialogue {
        beats: vec![Beat::Offer {
            options: vec![offer],
        }],
    })?;
    assert!(text.starts_with("frameworks-document 14\n"), "{text}");
    assert!(text.contains(" always tag 3 0 end\n"), "{text}");
    Ok(())
}

#[test]
fn a_branch_that_cannot_run_is_refused() -> Outcome {
    let mut fixture = Fixture::new()?;
    let refused = [
        // Nothing to branch on.
        vec![branch(Check::Always, Then::End, Then::End)],
        // A way to a beat that is not there.
        vec![branch(FLAG, Then::End, Then::Beat(9))],
        // Back to itself without asking the player: the turn would never end.
        vec![branch(FLAG, Then::Beat(0), Then::End)],
        vec![
            branch(FLAG, Then::Beat(1), Then::End),
            branch(FLAG, Then::End, Then::Beat(0)),
        ],
    ];
    for beats in refused {
        assert!(!kept(&mut fixture, Dialogue { beats }));
    }
    // A trade is alone in its run, whatever condition lies between.
    let run = |act, then| Beat::Do { act, then };
    let trade = Act::Trade {
        key: 0.into(),
        count: 1,
        give: 1.into(),
        units: 1,
    };
    let beats = vec![
        run(Act::AddTag(0.into()), Then::Beat(1)),
        branch(FLAG, Then::Beat(2), Then::End),
        run(trade, Then::End),
    ];
    assert!(!kept(&mut fixture, Dialogue { beats }));
    // Back through a line is fine: the player is asked on the way.
    let beats = vec![
        branch(FLAG, Then::Beat(1), Then::End),
        say("Again.", Then::Beat(0)),
    ];
    assert!(kept(&mut fixture, Dialogue { beats }));
    Ok(())
}

#[test]
fn the_fields_of_a_branch_are_typed_and_picked() -> Outcome {
    let mut held = gift();
    let beat = held.beats.first_mut().ok_or("no beat")?;
    let shown = |beat: &Beat| -> Vec<(&'static str, String)> {
        let fields = beat.fields().into_iter();
        fields.map(|field| (field.label, field.value)).collect()
    };
    let expected = [
        ("If", "tag"),
        ("Number", "0"),
        ("True", "2"),
        ("False", "1"),
    ];
    assert_eq!(
        shown(beat),
        expected.map(|(label, value)| (label, value.to_string()))
    );
    beat.set(Part::If(0), "item")?;
    beat.set(Part::IfKey(0), "4")?;
    beat.set(Part::IfValue(0), "2")?;
    beat.set(Part::Then, "end")?;
    beat.set(Part::Else, "2")?;
    let item = Check::Item {
        key: 4.into(),
        at_least: 2,
    };
    assert_eq!(*beat, branch(item, Then::End, Then::Beat(2)));
    beat.set(Part::If(0), "tag")?;
    assert_eq!(
        *beat,
        branch(Check::Tag { key: 4.into() }, Then::End, Then::Beat(2))
    );
    assert!(beat.set(Part::Else, "soon").is_err());
    Ok(())
}

#[test]
fn a_new_branch_is_renumbered_when_a_beat_goes() {
    let mut held = gift();
    assert_eq!(held.add("branch"), Some(3));
    let new = branch(FLAG, Then::End, Then::End);
    assert_eq!(held.beats.get(3), Some(&new));
    held.remove(1);
    let first = branch(FLAG, Then::Beat(1), Then::End);
    assert_eq!(held.beats.first(), Some(&first));
}

fn greetings() -> Dialogue {
    Dialogue {
        beats: vec![
            Beat::Random {
                ways: vec![(3, Then::Beat(1)), (1, Then::Beat(2))],
            },
            say("Good day, {0}.{key smith.day}", Then::End),
            say("Hail.", Then::End),
        ],
    }
}

#[test]
fn a_random_point_and_a_line_name_are_kept_in_the_document_and_edited() -> Outcome {
    let text = written(greetings()).map_err(|why| why.to_string())?;
    assert!(text.starts_with("frameworks-document 20\n"), "{text}");
    assert!(text.contains("random 2\nway 3 1\nway 1 2\n"), "{text}");
    let mut held = greetings();
    let shown = |held: &Dialogue, beat: usize| -> Vec<(&'static str, String)> {
        let fields = held.beats.get(beat).map(Beat::fields).into_iter().flatten();
        fields.map(|field| (field.label, field.value)).collect()
    };
    let drawn = [
        ("Weight", "3"),
        ("Then", "1"),
        ("Weight", "1"),
        ("Then", "2"),
    ];
    assert_eq!(shown(&held, 0), drawn.map(|(a, b)| (a, b.to_string())));
    assert_eq!(
        shown(&held, 1).get(1..3),
        Some(
            &[
                ("Text", "Good day, {0}.".into()),
                ("Key", "smith.day".into())
            ][..]
        )
    );
    let line = held.beats.get_mut(1).ok_or("no line")?;
    line.set(Part::Text, "Hello, {0}.")?;
    assert!(line.set(Part::LineKey, "two words").is_err());
    assert_eq!(*line, say("Hello, {0}.{key smith.day}", Then::End));
    line.set(Part::LineKey, "")?;
    assert_eq!(*line, say("Hello, {0}.", Then::End));
    let way = held.beats.get_mut(0).ok_or("no point")?;
    assert!(way.set(Part::Weight(0), "0").is_err());
    assert!(way.set(Part::Weight(0), "1001").is_err());
    assert!(way.set(Part::Then, "end").is_err());
    way.set(Part::Weight(1), "5")?;
    way.set(Part::Way(1), "end")?;
    assert!(way.add_answer());
    assert!(way.remove_answer(0));
    let ways = vec![(5, Then::End), (1, Then::End)];
    assert_eq!(*way, Beat::Random { ways });
    // A beat taken away renumbers the ways that pass it.
    let mut held = greetings();
    held.remove(1);
    let ways = vec![(3, Then::End), (1, Then::Beat(1))];
    assert_eq!(held.beats.first(), Some(&Beat::Random { ways }));
    Ok(())
}

#[test]
fn a_random_point_that_leads_to_itself_or_weighs_nothing_is_refused() {
    let random = |ways| Dialogue {
        beats: vec![Beat::Random { ways }, say("Hail.", Then::End)],
    };
    assert!(random(vec![(1, Then::Beat(1))]).admit().is_ok());
    assert!(random(vec![(1, Then::Beat(0))]).admit().is_err());
    assert!(random(vec![(0, Then::Beat(1))]).admit().is_err());
    assert!(random(Vec::new()).admit().is_err());
    assert!(random(vec![(1, Then::Beat(2))]).admit().is_err());
}

#[test]
fn a_line_is_asked_by_its_name_or_else_by_its_template() {
    let held = greetings();
    assert_eq!(
        held.lines(),
        [
            ("smith.day".to_string(), "Good day, {0}.".to_string()),
            ("Hail.".to_string(), "Hail.".to_string()),
        ]
    );
    let (name, template) =
        Dialogue::template("A {pause 0.50}{speed 030}{effect 007}{b} {key k}{key l}");
    assert_eq!(name.as_deref(), Some("k"));
    assert_eq!(template, "A {pause 0.5}{speed 30}{effect 7}{b} {key l}");
}

#[test]
fn a_dialogue_may_ask_that_a_quest_is_ready_and_a_state_tree_may_not() -> Outcome {
    let ready = Check::Quest {
        key: 0.into(),
        state: Check::READY,
    };
    let mut beat = branch(FLAG, Then::End, Then::End);
    beat.set(Part::If(0), "quest")?;
    beat.set(Part::IfValue(0), "ready")?;
    assert_eq!(beat, branch(ready.clone(), Then::End, Then::End));
    let state = beat
        .fields()
        .into_iter()
        .find(|field| field.label == "State");
    let state = state.ok_or("no state field")?;
    assert_eq!(state.value, "ready");
    assert!(state.choices.contains(&"ready"));
    let asks = Dialogue {
        beats: vec![branch(ready.clone(), Then::End, Then::End)],
    };
    assert!(
        written(asks)
            .map_err(|why| why.to_string())?
            .contains("branch quest 0 6 end end")
    );
    let tree = |asks| {
        let root = TreeState {
            name: "Root".into(),
            asks,
            ..TreeState::default()
        };
        StateTree {
            states: vec![root],
            ..StateTree::default()
        }
    };
    let active = Check::Quest {
        key: 0.into(),
        state: 2,
    };
    assert_eq!(tree(active).admit(), Ok(()));
    assert_eq!(tree(ready).admit(), Err(ContentError::StateAsks));
    Ok(())
}
