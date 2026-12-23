//! The branch of a dialogue and the condition that holds a tag: kept in the
//! document, checked and edited as fields.

use super::support::{Fixture, Outcome};
use visual::authoring::Refactor;
use visual::document::{decode, encode};
use visual::semantic::{Act, Beat, Check, Dialogue, Held, Offer, Part, Then};

fn say(text: &str, then: Then) -> Beat {
    Beat::Say {
        speaker: 1,
        text: text.into(),
        then,
    }
}

fn branch(check: Check, then: Then, otherwise: Then) -> Beat {
    Beat::Branch {
        check,
        then,
        otherwise,
    }
}

const FLAG: Check = Check::Tag { key: 0 };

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
        shown: Check::Always,
        usable: Check::Tag { key: 3 },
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
        key: 0,
        count: 1,
        give: 1,
        units: 1,
    };
    let beats = vec![
        run(Act::AddTag(0), Then::Beat(1)),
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
    beat.set(Part::If, "item")?;
    beat.set(Part::IfKey, "4")?;
    beat.set(Part::IfValue, "2")?;
    beat.set(Part::Then, "end")?;
    beat.set(Part::Else, "2")?;
    let item = Check::Item {
        key: 4,
        at_least: 2,
    };
    assert_eq!(*beat, branch(item, Then::End, Then::Beat(2)));
    beat.set(Part::If, "tag")?;
    assert_eq!(
        *beat,
        branch(Check::Tag { key: 4 }, Then::End, Then::Beat(2))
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
