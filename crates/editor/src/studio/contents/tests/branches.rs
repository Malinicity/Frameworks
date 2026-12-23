//! A branch of a dialogue made through the messages of its panel.

use super::{beats, talk};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{Message, Studio};
use visual::graph::GraphError;
use visual::semantic::{Beat, Check, Part, Then};

use super::super::TalkMsg;

#[test]
fn a_branch_is_made_in_the_panel_and_reads_a_tag() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Dialogue))));
    drop(studio.update(Message::Search(String::new())));
    talk(&mut studio, TalkMsg::Add("branch"));
    talk(&mut studio, TalkMsg::Add("say"));
    for (part, typed) in [(Part::IfKey, "2"), (Part::Else, "1")] {
        talk(&mut studio, TalkMsg::Type(0, part, typed.into()));
        talk(&mut studio, TalkMsg::Commit(0, part));
    }
    assert!(studio.declarations.error.is_none());
    let made = Beat::Branch {
        check: Check::Tag { key: 2 },
        then: Then::End,
        otherwise: Then::Beat(1),
    };
    assert_eq!(beats(&studio)?.first(), Some(&made));
    // Leading back to itself is refused and changes nothing.
    talk(&mut studio, TalkMsg::Type(0, Part::Then, "0".into()));
    talk(&mut studio, TalkMsg::Commit(0, Part::Then));
    assert!(studio.declarations.error.is_some());
    assert_eq!(beats(&studio)?.first(), Some(&made));
    talk(&mut studio, TalkMsg::Pick(0, Part::If, "item"));
    let Some(Beat::Branch { check, .. }) = beats(&studio)?.first() else {
        return Err(GraphError::Unresolved);
    };
    assert_eq!(
        *check,
        Check::Item {
            key: 2,
            at_least: 0
        }
    );
    drop(studio.update(Message::Undo));
    assert_eq!(beats(&studio)?.first(), Some(&made));
    Ok(())
}
