//! The panels of a timeline and of a table through the messages they send.

mod animations;
mod branches;
mod chosen;
mod documents;
mod parameters;
mod queries;
mod trees;
mod typed;
mod widgets;

use super::{Bend, Move, Msg, RowMsg, TimeMsg, TimePart};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{DockTab, Message, Studio};
use visual::graph::GraphError;
use visual::semantic::{Curve, Timeline, TrackSort};

fn say(studio: &mut Studio, message: TimeMsg) {
    drop(studio.update(Message::Content(Msg::Time(message))));
}

fn write(studio: &mut Studio, part: TimePart, text: &str) {
    say(studio, TimeMsg::Type(part, String::from(text)));
    say(studio, TimeMsg::Commit(part));
}

fn held(studio: &Studio) -> Result<&Timeline, GraphError> {
    let held = studio.content().and_then(|held| held.timeline());
    held.ok_or(GraphError::Unresolved)
}

#[test]
fn a_second_track_of_a_sort_gets_a_name_the_document_takes() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    let act = |studio: &mut Studio, act| drop(studio.update(Message::Declare(act)));
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = studio.declarations.selected();
    let class = class.ok_or(GraphError::Unresolved)?;
    act(&mut studio, Act::Create(NewSymbol::Timeline(class)));
    drop(studio.update(Message::Search(String::new())));
    for _ in 0..3 {
        say(&mut studio, TimeMsg::AddTrack(TrackSort::Float));
    }
    let names: Vec<&str> = held(&studio)?.tracks.iter().map(|at| &*at.name).collect();
    assert_eq!(names, ["Float", "Float2", "Float3"]);
    Ok(())
}

#[test]
fn a_timeline_is_made_in_its_panel_and_each_gesture_is_one_step() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    let act = |studio: &mut Studio, act| drop(studio.update(Message::Declare(act)));
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = studio.declarations.selected();
    let class = class.ok_or(GraphError::Unresolved)?;
    act(&mut studio, Act::Create(NewSymbol::Timeline(class)));
    // The panel opens with what is chosen.
    drop(studio.update(Message::Search(String::new())));
    assert_eq!(studio.dock, DockTab::Timeline);

    write(&mut studio, TimePart::Length, "2");
    say(&mut studio, TimeMsg::AddTrack(TrackSort::Float));
    let track = studio.contents.strip.track.ok_or(GraphError::Unresolved)?;
    write(&mut studio, TimePart::Track, "fade");
    say(&mut studio, TimeMsg::AddKey(track, 0.0));
    say(&mut studio, TimeMsg::AddKey(track, 1.0));
    write(&mut studio, TimePart::Value(0), "8");
    say(&mut studio, TimeMsg::AddKey(track, 2.0));
    let key = studio.contents.strip.key.ok_or(GraphError::Unresolved)?;
    let change = Move::To(1.5, Some((0, 4.0)));
    say(&mut studio, TimeMsg::Drop(track, key, change));
    let fade = held(&studio)?.track(track).ok_or(GraphError::Unresolved)?;
    assert_eq!(&*fade.name, "fade");
    let values = [0.5, 1.0, 1.25].map(|time| fade.at(time).first().copied());
    assert_eq!(values, [Some(4.0), Some(8.0), Some(6.0)]);

    // A cubic key starts smooth with the ones beside it.
    let middle = fade.keys.get(1).ok_or(GraphError::Unresolved)?.id;
    say(&mut studio, TimeMsg::Key(track, middle));
    say(&mut studio, TimeMsg::Bend(Bend::Cubic));
    say(
        &mut studio,
        TimeMsg::Drop(track, middle, Move::Slope(0, 3.0)),
    );
    write(&mut studio, TimePart::Arrive(0), "1");
    let slopes = |studio: &Studio| -> Result<(String, String), GraphError> {
        let strip = &studio.contents.strip;
        let text = |part| held(studio).map(|held| strip.text(held, part));
        Ok((text(TimePart::Arrive(0))?, text(TimePart::Leave(0))?))
    };
    let pair = |a: &str, b: &str| (String::from(a), String::from(b));
    assert_eq!(slopes(&studio)?, pair("1", "3"));
    drop(studio.update(Message::Undo));
    assert_eq!(slopes(&studio)?, pair("3", "3"));
    drop(studio.update(Message::Undo));
    drop(studio.update(Message::Undo));
    let fade = held(&studio)?.track(track).ok_or(GraphError::Unresolved)?;
    assert!(fade.keys.iter().all(|key| key.curve == Curve::Linear));

    // Two keys of a value cannot meet, and a length cannot leave one out.
    say(
        &mut studio,
        TimeMsg::Drop(track, middle, Move::To(0.0, None)),
    );
    assert!(studio.declarations.error.is_some());
    write(&mut studio, TimePart::Length, "1");
    assert!(studio.declarations.error.is_some());
    assert!((held(&studio)?.length.get() - 2.0).abs() < f64::EPSILON);
    say(&mut studio, TimeMsg::Head(9.0));
    assert!((studio.contents.strip.head - 2.0).abs() < f64::EPSILON);
    Ok(())
}

#[test]
fn a_table_opens_its_grid_and_the_chosen_row_moves_with_its_choice() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    let act = |studio: &mut Studio, act| drop(studio.update(Message::Declare(act)));
    let rows = |studio: &mut Studio, message| {
        drop(studio.update(Message::Content(Msg::Rows(message))));
    };
    act(&mut studio, Act::Create(NewSymbol::Structure));
    let structure = studio.declarations.selected();
    let structure = structure.ok_or(GraphError::Unresolved)?;
    act(&mut studio, Act::Create(NewSymbol::Table(structure)));
    drop(studio.update(Message::Search(String::new())));
    assert_eq!(studio.dock, DockTab::Table);

    rows(&mut studio, RowMsg::Add);
    rows(&mut studio, RowMsg::Add);
    let names = |studio: &Studio| -> Option<Vec<String>> {
        let table = studio.content()?.table()?;
        Some(table.rows.iter().map(|row| row.name.to_string()).collect())
    };
    rows(&mut studio, RowMsg::Select(0));
    rows(&mut studio, RowMsg::Select(0));
    assert_eq!(studio.contents.rows.open, Some(0));
    rows(&mut studio, RowMsg::Lower);
    assert_eq!(names(&studio), Some(vec!["Row 2".into(), "Row".into()]));
    assert_eq!(studio.contents.rows.open, Some(1));
    // The last row cannot go further down.
    let before = studio.session().revision();
    rows(&mut studio, RowMsg::Lower);
    assert_eq!(studio.session().revision(), before);
    assert_eq!(studio.contents.rows.open, Some(1));
    rows(&mut studio, RowMsg::Raise);
    assert_eq!(names(&studio), Some(vec!["Row".into(), "Row 2".into()]));
    let _ = studio.view();
    Ok(())
}

fn talk(studio: &mut Studio, message: super::TalkMsg) {
    drop(studio.update(Message::Content(Msg::Talk(message))));
}

fn beats(studio: &Studio) -> Result<&[visual::semantic::Beat], GraphError> {
    let held = studio.content().and_then(|held| held.dialogue());
    held.map(|held| held.beats.as_slice())
        .ok_or(GraphError::Unresolved)
}

#[test]
fn a_dialogue_is_made_in_its_panel_and_each_gesture_is_one_step() -> Result<(), GraphError> {
    use super::TalkMsg;
    use visual::semantic::{Answer, Beat, Part, Then};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Dialogue))));
    drop(studio.update(Message::Search(String::new())));
    assert_eq!(studio.dock, DockTab::Dialogue);

    talk(&mut studio, TalkMsg::Add("say"));
    talk(&mut studio, TalkMsg::Add("offer"));
    talk(&mut studio, TalkMsg::Add("say"));
    talk(&mut studio, TalkMsg::Type(0, Part::Text, "Welcome.".into()));
    talk(&mut studio, TalkMsg::Commit(0, Part::Text));
    talk(&mut studio, TalkMsg::Type(0, Part::Then, "1".into()));
    talk(&mut studio, TalkMsg::Commit(0, Part::Then));
    talk(&mut studio, TalkMsg::AddAnswer(1));
    let answer = |part| Part::Answer(1, part);
    talk(
        &mut studio,
        TalkMsg::Pick(1, answer(Answer::Usable(0)), "item"),
    );
    talk(
        &mut studio,
        TalkMsg::Type(1, answer(Answer::Then), "2".into()),
    );
    talk(&mut studio, TalkMsg::Commit(1, answer(Answer::Then)));
    let held = beats(&studio)?;
    let Some(Beat::Say { text, then, .. }) = held.first() else {
        return Err(GraphError::Unresolved);
    };
    assert_eq!((&**text, *then), ("Welcome.", Then::Beat(1)));
    let Some(Beat::Offer { options }) = held.get(1) else {
        return Err(GraphError::Unresolved);
    };
    assert_eq!(options.len(), 2);
    assert_eq!(options.get(1).map(|offer| offer.then), Some(Then::Beat(2)));

    // Something that cannot be said is refused, stays typed, and changes nothing.
    talk(&mut studio, TalkMsg::Type(0, Part::Then, "9".into()));
    talk(&mut studio, TalkMsg::Commit(0, Part::Then));
    assert!(studio.declarations.error.is_some());
    let held = beats(&studio)?;
    assert!(matches!(
        held.first(),
        Some(Beat::Say {
            then: Then::Beat(1),
            ..
        })
    ));

    // Taking a beat away renumbers what led to the ones after it.
    talk(&mut studio, TalkMsg::Remove(0));
    let held = beats(&studio)?;
    assert_eq!(held.len(), 2);
    let Some(Beat::Offer { options }) = held.first() else {
        return Err(GraphError::Unresolved);
    };
    assert_eq!(options.get(1).map(|offer| offer.then), Some(Then::Beat(1)));
    drop(studio.update(Message::Undo));
    assert_eq!(beats(&studio)?.len(), 3);
    Ok(())
}

#[test]
fn a_random_point_and_a_line_key_are_made_in_the_panel() -> Result<(), GraphError> {
    use super::TalkMsg;
    use visual::semantic::{Beat, Part, Then};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Dialogue))));
    drop(studio.update(Message::Search(String::new())));
    talk(&mut studio, TalkMsg::Add("random"));
    talk(&mut studio, TalkMsg::Add("say"));
    talk(&mut studio, TalkMsg::AddAnswer(0));
    talk(&mut studio, TalkMsg::RemoveAnswer(0, 0));
    talk(&mut studio, TalkMsg::Type(0, Part::Weight(0), "4".into()));
    talk(&mut studio, TalkMsg::Commit(0, Part::Weight(0)));
    talk(&mut studio, TalkMsg::Type(0, Part::Way(1), "1".into()));
    talk(&mut studio, TalkMsg::Commit(0, Part::Way(1)));
    talk(
        &mut studio,
        TalkMsg::Type(1, Part::LineKey, "npc.hello".into()),
    );
    talk(&mut studio, TalkMsg::Commit(1, Part::LineKey));
    talk(&mut studio, TalkMsg::Type(1, Part::Text, "Hello.".into()));
    talk(&mut studio, TalkMsg::Commit(1, Part::Text));
    let held = beats(&studio)?;
    let ways = vec![(4, Then::End), (1, Then::Beat(1))];
    assert_eq!(held.first(), Some(&Beat::Random { ways }));
    let said = Beat::Say {
        speaker: 0,
        text: "Hello.{key npc.hello}".into(),
        then: Then::End,
    };
    assert_eq!(held.get(1), Some(&said));
    Ok(())
}

#[test]
fn what_is_written_in_a_panel_is_applied_when_its_author_goes_on() -> Result<(), GraphError> {
    use super::{QueryMsg, TalkMsg, TreeMsg};
    use visual::semantic::{Beat, Part, QueryField, TreeField};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Dialogue))));
    drop(studio.update(Message::Search(String::new())));
    talk(&mut studio, TalkMsg::Add("say"));
    talk(&mut studio, TalkMsg::Add("say"));
    // Another field, then a button: neither waits for Enter.
    talk(&mut studio, TalkMsg::Type(0, Part::Text, "First.".into()));
    talk(&mut studio, TalkMsg::Type(1, Part::Text, "Second.".into()));
    talk(&mut studio, TalkMsg::Add("say"));
    let held = beats(&studio)?;
    let said = |at: usize| match held.get(at) {
        Some(Beat::Say { text, .. }) => Some(&**text),
        _ => None,
    };
    assert_eq!((said(0), said(1)), (Some("First."), Some("Second.")));

    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    let tree = |studio: &mut Studio, message| {
        drop(studio.update(Message::Content(Msg::Tree(message))));
    };
    tree(&mut studio, TreeMsg::Type(TreeField::Name, "Idle".into()));
    tree(&mut studio, TreeMsg::AddState);
    let named = studio.content().and_then(|held| held.state_tree());
    let named = named.ok_or(GraphError::Unresolved)?;
    assert_eq!(named.states.first().map(|state| &*state.name), Some("Idle"));

    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Query))));
    let radius = QueryField::Number(0);
    let ask = |studio: &mut Studio, message| {
        drop(studio.update(Message::Content(Msg::Query(message))));
    };
    ask(&mut studio, QueryMsg::Type(radius, "7".into()));
    ask(&mut studio, QueryMsg::AddTest("distance"));
    let asked = studio.content().and_then(|held| held.query());
    let asked = asked.ok_or(GraphError::Unresolved)?;
    let first = asked.generator.numbers().next();
    assert_eq!(first.map(|(_, number)| number).as_deref(), Some("7"));
    Ok(())
}
