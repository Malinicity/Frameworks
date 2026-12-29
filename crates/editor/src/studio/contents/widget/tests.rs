//! The fields only some classes of control have, as the inspector writes them.

use super::super::{Msg as ContentMsg, WidgetAxis, WidgetMsg, WidgetTyped};
use super::State;
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{Message, Studio};
use visual::graph::GraphError;
use visual::semantic::{ScrollBar, WidgetClass, WidgetNode, WidgetProperty, WidgetSide};

fn say(studio: &mut Studio, message: WidgetMsg) {
    drop(studio.update(Message::Content(ContentMsg::Widget(message))));
}

fn write(studio: &mut Studio, part: WidgetTyped, text: &str) {
    say(studio, WidgetMsg::Type(part, String::from(text)));
    say(studio, WidgetMsg::Commit(part));
}

fn chosen(studio: &Studio) -> Result<&WidgetNode, &'static str> {
    let held = studio.content().and_then(|held| held.widget());
    let held = held.ok_or("no widget")?;
    studio.contents.widget.chosen(held).ok_or("no control")
}

/// A new control of `class` under the root, chosen.
fn added(studio: &mut Studio, class: WidgetClass) {
    say(studio, WidgetMsg::Open(visual::semantic::PartId(1)));
    say(studio, WidgetMsg::Add(class));
}

#[test]
fn the_fields_of_the_later_classes_write_the_widget_and_refuse_what_is_not_theirs()
-> Result<(), Box<dyn std::error::Error>> {
    let mut studio = Studio::new().map_err(GraphError::message)?;
    studio.workspace.create().map_err(GraphError::message)?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Widget))));
    drop(studio.update(Message::Search(String::new())));

    added(&mut studio, WidgetClass::Option);
    say(&mut studio, WidgetMsg::AddItem);
    say(&mut studio, WidgetMsg::AddItem);
    write(&mut studio, WidgetTyped::Item(1), "High");
    say(&mut studio, WidgetMsg::RemoveItem(0));
    assert_eq!(chosen(&studio)?.settings.items, [Box::from("High")]);

    added(&mut studio, WidgetClass::Scroll);
    let bar = WidgetMsg::Bar(WidgetAxis::Horizontal, ScrollBar::Disabled);
    say(&mut studio, bar);
    say(&mut studio, WidgetMsg::FollowFocus(true));
    let held = &chosen(&studio)?.settings;
    assert_eq!(held.bars, (ScrollBar::Disabled, ScrollBar::Auto));
    assert!(held.follow_focus);

    added(&mut studio, WidgetClass::HSlider);
    write(&mut studio, WidgetTyped::Maximum, "1");
    write(&mut studio, WidgetTyped::Step, "0.1");
    write(&mut studio, WidgetTyped::Value, "0.5");
    let node = chosen(&studio)?;
    assert_eq!(node.values.value.get(), 0.5);
    assert_eq!(node.settings.step.map(|step| step.get()), Some(0.1));
    write(&mut studio, WidgetTyped::Step, "");
    assert_eq!(chosen(&studio)?.settings.step, None);
    write(&mut studio, WidgetTyped::Maximum, "0");
    assert!(studio.declarations.error.is_some());
    // What was refused stays typed, and the control as it was.
    let node = chosen(&studio)?;
    assert_eq!(node.values.maximum.get(), 1.0);
    let shown = State::text(&studio.contents.widget, WidgetTyped::Maximum, node);
    assert_eq!(shown, "0");

    added(&mut studio, WidgetClass::NinePatch);
    write(&mut studio, WidgetTyped::Margin(WidgetSide::Left), "8");
    assert_eq!(chosen(&studio)?.settings.margins.left, 8);
    write(&mut studio, WidgetTyped::Margin(WidgetSide::Left), "-1");
    assert!(studio.declarations.error.is_some());

    added(&mut studio, WidgetClass::Grid);
    write(&mut studio, WidgetTyped::Columns, "3");
    assert_eq!(chosen(&studio)?.settings.columns, 3);
    Ok(())
}

#[test]
fn the_state_a_control_starts_in_is_set_from_the_inspector()
-> Result<(), Box<dyn std::error::Error>> {
    let mut studio = Studio::new().map_err(GraphError::message)?;
    studio.workspace.create().map_err(GraphError::message)?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Widget))));
    drop(studio.update(Message::Search(String::new())));

    added(&mut studio, WidgetClass::CheckBox);
    say(
        &mut studio,
        WidgetMsg::Starts(WidgetProperty::Pressed(true)),
    );
    assert!(chosen(&studio)?.settings.pressed);

    added(&mut studio, WidgetClass::Option);
    say(&mut studio, WidgetMsg::AddItem);
    say(&mut studio, WidgetMsg::AddItem);
    say(&mut studio, WidgetMsg::Starts(WidgetProperty::Selected(1)));
    assert_eq!(chosen(&studio)?.settings.selected, 1);
    say(&mut studio, WidgetMsg::RemoveItem(0));
    assert_eq!(chosen(&studio)?.settings.selected, 0);

    added(&mut studio, WidgetClass::Tab);
    let tabs = chosen(&studio)?.id;
    say(&mut studio, WidgetMsg::Add(WidgetClass::Panel));
    say(&mut studio, WidgetMsg::Open(tabs));
    say(&mut studio, WidgetMsg::Add(WidgetClass::Panel));
    let page = chosen(&studio)?.id;
    say(&mut studio, WidgetMsg::Open(tabs));
    say(
        &mut studio,
        WidgetMsg::Starts(WidgetProperty::CurrentTab(Some(page))),
    );
    assert_eq!(chosen(&studio)?.settings.tab, Some(page));
    Ok(())
}
