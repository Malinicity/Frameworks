use super::*;
use crate::graph::{ContextRequest, ContextTarget};
use crate::studio::declare::NewSymbol;
use crate::studio::files::Dialog;
use crate::studio::{Menu, menu::Submenu};
use visual::graph::{GraphError, Literal, Position};

fn declared() -> Result<(Studio, SymbolId), GraphError> {
    let mut studio = Studio::new()?;
    let _ = studio.update(Message::Declare(Act::Create(NewSymbol::Member)));
    let id = studio.declarations.selected();
    Ok((studio, id.ok_or(GraphError::MissingNode)?))
}

fn value(studio: &Studio, id: SymbolId) -> Option<Literal> {
    let symbols = studio.workspace.document()?.authoring().symbols();
    Some(symbols.variable(id)?.default.clone())
}

fn write(studio: &mut Studio, act: fn(String) -> Act, text: &str) {
    let _ = studio.update(Message::Declare(act(String::from(text))));
}

#[test]
fn what_is_written_is_applied_when_another_thing_is_chosen() -> Result<(), GraphError> {
    let (mut studio, id) = declared()?;
    write(&mut studio, Act::Name, "speed");
    assert_ne!(
        studio
            .workspace
            .document()
            .and_then(|d| Some(d.authoring().symbols().variable(id)?.name.contains("speed"))),
        Some(true)
    );
    let _ = studio.update(Message::Select(None));
    let document = studio.workspace.document().ok_or(GraphError::MissingNode)?;
    let variable = document.authoring().symbols().variable(id);
    assert!(variable.is_some_and(|variable| variable.name.contains("speed")));
    Ok(())
}

#[test]
fn escape_takes_back_what_is_written() -> Result<(), GraphError> {
    let (mut studio, id) = declared()?;
    let held = value(&studio, id);
    write(&mut studio, Act::Value, "true");
    let _ = studio.update(Message::Reference(Msg::Leave));
    let _ = studio.update(Message::Select(None));
    assert_eq!(value(&studio, id), held);
    Ok(())
}

/// One of each of what a timer, a worker or the window reports.
fn arrivals() -> Vec<Message> {
    vec![
        Message::Run(run::Msg::Passed(0, debugger::Passage::default())),
        Message::Run(run::Msg::Traced(0)),
        Message::Run(run::Msg::Kept(std::path::PathBuf::from("preview"))),
        Message::Run(run::Msg::Unclosed(String::from("busy"))),
        Message::Resize(crate::studio::resize::Msg::Window(iced::Size::new(
            800.0, 600.0,
        ))),
        Message::Build(build::Msg::Export(build::Event::Done(Ok(String::new())))),
    ]
}

#[test]
fn what_arrives_by_itself_leaves_the_field_and_the_popups_alone() -> Result<(), GraphError> {
    for arrival in arrivals() {
        let (mut studio, id) = declared()?;
        let held = value(&studio, id);
        write(&mut studio, Act::Value, "-");
        studio.menu = Some(Menu::File);
        studio.submenu = Some(Submenu::Align);
        studio.context = Some(ContextRequest {
            tab: studio.workspace.active,
            revision: studio.session().revision(),
            target: ContextTarget::Canvas,
            position: Position::new(0, 0),
            screen: iced::Point::ORIGIN,
        });
        let _ = studio.update(arrival);
        assert_eq!(studio.written, Some(Field::Value));
        assert!(studio.declarations.error.is_none());
        assert_eq!(value(&studio, id), held);
        assert_eq!(studio.menu, Some(Menu::File));
        assert_eq!(studio.submenu, Some(Submenu::Align));
        assert!(studio.context.is_some());
    }
    Ok(())
}

#[test]
fn a_pending_decision_does_not_lose_what_arrives() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    studio.files.ask(Dialog::Commands(String::new()));
    let _ = studio.update(Message::Run(run::Msg::Unclosed(String::from("busy"))));
    assert_eq!(
        studio.status,
        "A game could not be ended cleanly · see Output"
    );
    Ok(())
}

#[test]
fn why_a_value_is_not_taken_outlives_its_field() -> Result<(), GraphError> {
    let (mut studio, id) = declared()?;
    let held = value(&studio, id);
    write(&mut studio, Act::Value, "not a value");
    let _ = studio.update(Message::Select(None));
    assert_eq!(value(&studio, id), held);
    assert_ne!(studio.status, "Ready");
    Ok(())
}
