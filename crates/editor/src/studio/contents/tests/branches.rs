//! A branch of a dialogue made through the messages of its panel.

use super::{beats, talk};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{Message, Studio};
use visual::graph::GraphError;
use visual::semantic::{Answer, Beat, Check, Gate, Part, Then};

use super::super::{TalkMsg, event_choices};

#[test]
fn a_branch_is_made_in_the_panel_and_reads_a_tag() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Dialogue))));
    drop(studio.update(Message::Search(String::new())));
    talk(&mut studio, TalkMsg::Add("branch"));
    talk(&mut studio, TalkMsg::Add("say"));
    for (part, typed) in [(Part::IfKey(0), "2"), (Part::Else, "1")] {
        talk(&mut studio, TalkMsg::Type(0, part, typed.into()));
        talk(&mut studio, TalkMsg::Commit(0, part));
    }
    assert!(studio.declarations.error.is_none());
    let made = Beat::Branch {
        checks: vec![Check::Tag { key: 2.into() }],
        then: Then::End,
        otherwise: Then::Beat(1),
    };
    assert_eq!(beats(&studio)?.first(), Some(&made));
    // Leading back to itself is refused and changes nothing.
    talk(&mut studio, TalkMsg::Type(0, Part::Then, "0".into()));
    talk(&mut studio, TalkMsg::Commit(0, Part::Then));
    assert!(studio.declarations.error.is_some());
    assert_eq!(beats(&studio)?.first(), Some(&made));
    talk(&mut studio, TalkMsg::Pick(0, Part::If(0), "item"));
    let Some(Beat::Branch { checks, .. }) = beats(&studio)?.first() else {
        return Err(GraphError::Unresolved);
    };
    let item = Check::Item {
        key: 2.into(),
        at_least: 0,
    };
    assert_eq!(checks, std::slice::from_ref(&item));
    drop(studio.update(Message::Undo));
    assert_eq!(beats(&studio)?.first(), Some(&made));
    Ok(())
}

#[test]
fn an_action_is_offered_only_the_events_a_build_takes_and_keeps_saying_a_refused_one() {
    let names = ["Chime", "Tagged", "Bell"];
    let accepted = [true, false, true];
    let (offered, now) = event_choices(&names, Some(&accepted), 100);
    assert_eq!(
        offered,
        [(100, String::from("Chime")), (102, String::from("Bell"))]
    );
    assert_eq!(now, offered.first().cloned());
    let (_, now) = event_choices(&names, Some(&accepted), 101);
    let said = String::from("Tagged (refused: its row has a tag)");
    assert_eq!(now, Some((101, said)));
    let (_, now) = event_choices(&names, Some(&accepted), 7);
    let said = String::from("7 (refused: no such event)");
    assert_eq!(now, Some((7, said)));
    // A document that installs no game takes any number.
    let (offered, now) = event_choices(&names, None, 7);
    assert_eq!(offered.len(), 3);
    assert_eq!(now, Some((7, String::from("7"))));
}

#[test]
fn the_conditions_of_an_answer_are_added_and_taken_away_in_the_panel() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Dialogue))));
    drop(studio.update(Message::Search(String::new())));
    talk(&mut studio, TalkMsg::Add("offer"));
    let gate = Gate::Usable(0);
    talk(&mut studio, TalkMsg::AddCondition(0, gate));
    let word = Part::Answer(0, Answer::Usable(1));
    talk(&mut studio, TalkMsg::Pick(0, word, "item"));
    assert!(studio.declarations.error.is_none());
    let item = Check::Item {
        key: 0.into(),
        at_least: 0,
    };
    let asked = |studio: &Studio| -> Result<Vec<Check>, GraphError> {
        let beat = beats(studio)?.first().ok_or(GraphError::Unresolved)?;
        Ok(beat.conditions(gate).to_vec())
    };
    assert_eq!(asked(&studio)?, [Check::Always, item.clone()]);
    talk(&mut studio, TalkMsg::RemoveCondition(0, gate, 0));
    assert_eq!(asked(&studio)?, std::slice::from_ref(&item));
    // The last one stays, and the refusal is said.
    talk(&mut studio, TalkMsg::RemoveCondition(0, gate, 0));
    assert!(studio.declarations.error.is_some());
    assert_eq!(asked(&studio)?, std::slice::from_ref(&item));
    drop(studio.update(Message::Undo));
    assert_eq!(asked(&studio)?, [Check::Always, item]);
    for _ in 0..8 {
        talk(&mut studio, TalkMsg::AddCondition(0, gate));
    }
    assert_eq!(asked(&studio)?.len(), 8);
    assert!(studio.declarations.error.is_some());
    Ok(())
}
