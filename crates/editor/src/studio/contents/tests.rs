//! The panels of a timeline and of a table through the messages they send.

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
        TalkMsg::Pick(1, answer(Answer::Usable), "item"),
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

fn tree(studio: &mut Studio, message: super::TreeMsg) {
    drop(studio.update(Message::Content(Msg::Tree(message))));
}

fn set(studio: &mut Studio, part: visual::semantic::TreeField, text: &str) {
    tree(studio, super::TreeMsg::Type(part, String::from(text)));
    tree(studio, super::TreeMsg::Commit(part));
}

fn states(studio: &Studio) -> Result<&[visual::semantic::TreeState], GraphError> {
    let held = studio.content().and_then(|held| held.state_tree());
    let held = held.map(|held| held.states.as_slice());
    held.ok_or(GraphError::Unresolved)
}

fn names(studio: &Studio) -> Result<Vec<&str>, GraphError> {
    Ok(states(studio)?.iter().map(|state| &*state.name).collect())
}

fn state(studio: &Studio, at: usize) -> Result<&visual::semantic::TreeState, GraphError> {
    states(studio)?.get(at).ok_or(GraphError::Unresolved)
}

#[test]
fn a_state_tree_is_made_in_its_panel_and_each_gesture_is_one_step() -> Result<(), GraphError> {
    use super::TreeMsg;
    use visual::semantic::{TreeField, TreeWhen};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    // The panel opens with what is chosen.
    drop(studio.update(Message::Search(String::new())));
    assert_eq!(studio.dock, DockTab::StateTree);

    tree(&mut studio, TreeMsg::AddState);
    assert_eq!(studio.contents.tree.open, 1);
    set(&mut studio, TreeField::Name, "Idle");
    tree(&mut studio, TreeMsg::Open(0));
    tree(&mut studio, TreeMsg::AddState);
    set(&mut studio, TreeField::Name, "Move");
    tree(&mut studio, TreeMsg::AddRule);
    tree(&mut studio, TreeMsg::To(0, 1));
    set(&mut studio, TreeField::Value(0), "Arrived");
    tree(&mut studio, TreeMsg::AddTask("game"));
    set(&mut studio, TreeField::Task(0), "Walk");
    set(&mut studio, TreeField::Tags, "State.Moving");
    assert_eq!(names(&studio)?, ["Root", "Idle", "Move"]);
    let rule = state(&studio, 2)?
        .rules
        .first()
        .ok_or(GraphError::Unresolved)?;
    assert_eq!(
        (&rule.when, rule.to),
        (&TreeWhen::Event("Arrived".into()), 1)
    );

    // What is refused stays typed, beside the reason.
    set(&mut studio, TreeField::Tags, "not a tag");
    assert!(studio.declarations.error.is_some());
    let typed = Some((TreeField::Tags, String::from("not a tag")));
    assert_eq!(studio.contents.tree.typed, typed);
    assert_eq!(state(&studio, 2)?.shown(TreeField::Tags), "State.Moving");

    // The chosen state moves up among its siblings, and rules follow them.
    tree(&mut studio, TreeMsg::Shift(true));
    assert_eq!(studio.contents.tree.open, 1);
    assert_eq!(names(&studio)?, ["Root", "Move", "Idle"]);
    let to = state(&studio, 1)?.rules.first().map(|rule| rule.to);
    assert_eq!(to, Some(2));
    drop(studio.update(Message::Undo));
    assert_eq!(names(&studio)?, ["Root", "Idle", "Move"]);

    // Deleting a state takes the rules that led to it, and undo brings both.
    tree(&mut studio, TreeMsg::Open(1));
    tree(&mut studio, TreeMsg::Remove);
    assert_eq!(studio.contents.tree.open, 0);
    assert_eq!(names(&studio)?, ["Root", "Move"]);
    assert!(state(&studio, 1)?.rules.is_empty());
    drop(studio.update(Message::Undo));
    assert_eq!(names(&studio)?.len(), 3);
    assert_eq!(state(&studio, 2)?.rules.len(), 1);
    Ok(())
}

#[test]
fn a_state_asks_the_other_systems_and_acts_on_them_from_the_panel() -> Result<(), GraphError> {
    use super::TreeMsg;
    use visual::semantic::{Act as Does, ActPart, AskPart, Check, TreeField, TreeTask};
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Dialogue))));
    let greeting = studio
        .declarations
        .selected()
        .ok_or(GraphError::Unresolved)?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));

    tree(&mut studio, TreeMsg::PickAsks("item"));
    set(&mut studio, TreeField::Asks(AskPart::Key), "2");
    set(&mut studio, TreeField::Asks(AskPart::Value), "3");
    tree(&mut studio, TreeMsg::AddTask("do"));
    tree(&mut studio, TreeMsg::PickAct(0, "give"));
    set(&mut studio, TreeField::Act(0, ActPart::Key), "1");
    set(&mut studio, TreeField::Act(0, ActPart::Count), "4");
    tree(&mut studio, TreeMsg::AddTask("talk"));
    tree(&mut studio, TreeMsg::Talk(1, greeting));
    let root = state(&studio, 0)?;
    let item = Check::Item {
        key: 2,
        at_least: 3,
    };
    assert_eq!(root.asks, item);
    let tasks = [
        TreeTask::Do(Does::GiveItem { key: 1, count: 4 }),
        TreeTask::Talk(Some(greeting)),
    ];
    assert_eq!(root.tasks, tasks);

    // An act that moves nothing cannot move none.
    set(&mut studio, TreeField::Act(0, ActPart::Count), "0");
    assert!(studio.declarations.error.is_some());
    drop(studio.update(Message::Undo));
    assert_eq!(state(&studio, 0)?.tasks.len(), 2);
    Ok(())
}
