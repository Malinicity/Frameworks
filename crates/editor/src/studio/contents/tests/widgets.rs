//! A widget authored from its panel.

use super::super::{Msg, WidgetMsg, WidgetPick, WidgetTyped};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{DockTab, Message, Studio};
use visual::graph::GraphError;
use visual::semantic::{
    Edges, FocusMode, MouseFilter, PartId, Sizing, Widget, WidgetClass, WidgetNode, WidgetSide,
    WidgetSignal,
};

fn say(studio: &mut Studio, message: WidgetMsg) {
    drop(studio.update(Message::Content(Msg::Widget(message))));
}

fn write(studio: &mut Studio, part: WidgetTyped, text: &str) {
    say(studio, WidgetMsg::Type(part, String::from(text)));
    say(studio, WidgetMsg::Commit(part));
}

fn held(studio: &Studio) -> Result<&Widget, GraphError> {
    let held = studio.content().and_then(|held| held.widget());
    held.ok_or(GraphError::Unresolved)
}

fn chosen(studio: &Studio) -> Result<&WidgetNode, GraphError> {
    let held = studio.contents.widget.chosen(held(studio)?);
    held.ok_or(GraphError::Unresolved)
}

fn names(studio: &Studio) -> Result<Vec<&str>, GraphError> {
    Ok(held(studio)?.nodes.iter().map(|node| &*node.name).collect())
}

fn made() -> Result<Studio, GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Widget))));
    // The panel opens with what is chosen.
    drop(studio.update(Message::Search(String::new())));
    Ok(studio)
}

#[test]
fn toggle_mode_a_texture_and_the_values_of_a_bar_are_set_from_the_inspector()
-> Result<(), Box<dyn std::error::Error>> {
    let scratch = crate::storage::tests::Scratch::new()?;
    std::fs::write(scratch.file("project.godot"), "config_version=5\n")?;
    std::fs::write(scratch.file("face.png"), "")?;
    let record =
        "[remap]\n\nimporter=\"texture\"\ntype=\"CompressedTexture2D\"\nuid=\"uid://t1\"\n";
    std::fs::write(scratch.file("face.png.import"), record)?;
    let mut studio = made().map_err(GraphError::message)?;
    studio.choose_project(Some(scratch.path().to_path_buf()));

    say(&mut studio, WidgetMsg::Add(WidgetClass::Button));
    say(&mut studio, WidgetMsg::Toggle(true));
    assert!(chosen(&studio).map_err(GraphError::message)?.toggle);

    let root = PartId(1);
    say(&mut studio, WidgetMsg::Open(root));
    say(&mut studio, WidgetMsg::Add(WidgetClass::TextureRect));
    let texture = |studio: &Studio| {
        let node = chosen(studio).ok()?;
        let held = node.texture.as_ref()?;
        Some((held.uid.to_string(), held.path.to_string()))
    };
    let trouble = |studio: &Studio| studio.texture_trouble(chosen(studio).ok()?);
    write(&mut studio, WidgetTyped::Texture, " res://face.png ");
    let known = (String::from("uid://t1"), String::from("res://face.png"));
    assert_eq!(texture(&studio), Some(known));
    assert_eq!(trouble(&studio), None);
    // A file that is not there is kept, and told.
    write(&mut studio, WidgetTyped::Texture, "res://gone.png");
    let gone = (String::new(), String::from("res://gone.png"));
    assert_eq!(texture(&studio), Some(gone));
    let told = String::from("The project has no res://gone.png");
    assert_eq!(trouble(&studio), Some(told));
    write(&mut studio, WidgetTyped::Texture, "face.png");
    assert!(studio.declarations.error.is_some());
    say(&mut studio, WidgetMsg::Open(root));
    say(&mut studio, WidgetMsg::Add(WidgetClass::ProgressBar));
    let values = |studio: &Studio| {
        let held = chosen(studio).map_err(GraphError::message)?.values;
        let held = [held.minimum, held.maximum, held.value];
        Ok::<_, &'static str>(held.map(|held| held.get()))
    };
    write(&mut studio, WidgetTyped::Maximum, "200");
    write(&mut studio, WidgetTyped::Value, "150");
    assert_eq!(values(&studio)?, [0.0, 200.0, 150.0]);
    // As in Godot, a limit takes the value with it.
    write(&mut studio, WidgetTyped::Maximum, "100");
    assert_eq!(values(&studio)?, [0.0, 100.0, 100.0]);
    write(&mut studio, WidgetTyped::Minimum, "300");
    assert!(studio.declarations.error.is_some());
    assert_eq!(values(&studio)?, [0.0, 100.0, 100.0]);
    write(&mut studio, WidgetTyped::Value, "120");
    assert!(studio.declarations.error.is_some());

    say(&mut studio, WidgetMsg::Open(root));
    say(&mut studio, WidgetMsg::Add(WidgetClass::TextureRect));
    write(&mut studio, WidgetTyped::Texture, "res://face.png");
    write(&mut studio, WidgetTyped::Texture, "");
    assert_eq!(texture(&studio), None);
    Ok(())
}

#[test]
fn clipping_a_tooltip_and_how_a_control_takes_input_are_set_from_the_inspector()
-> Result<(), GraphError> {
    let mut studio = made()?;
    say(&mut studio, WidgetMsg::Add(WidgetClass::Panel));
    say(&mut studio, WidgetMsg::Clip(true));
    write(&mut studio, WidgetTyped::Tooltip, "Opens the bag");
    say(&mut studio, WidgetMsg::Pick(WidgetPick::Mouse));
    say(&mut studio, WidgetMsg::Mouse(Some(MouseFilter::Ignore)));
    assert_eq!(studio.contents.widget.picking, None);
    say(&mut studio, WidgetMsg::FocusMode(Some(FocusMode::All)));
    let node = chosen(&studio)?;
    assert!(node.clip);
    assert_eq!(&*node.tooltip, "Opens the bag");
    assert_eq!(node.mouse, Some(MouseFilter::Ignore));
    assert_eq!(node.focus_mode, Some(FocusMode::All));
    drop(studio.update(Message::Undo));
    assert_eq!(chosen(&studio)?.focus_mode, None);
    drop(studio.update(Message::Undo));
    assert_eq!(chosen(&studio)?.mouse, None);
    assert!(chosen(&studio)?.clip);
    Ok(())
}

#[test]
fn a_tree_of_controls_is_made_in_the_panel_and_each_gesture_is_one_step() -> Result<(), GraphError>
{
    let mut studio = made()?;
    assert_eq!(studio.dock, DockTab::Widget);
    let root = chosen(&studio)?.id;

    // Working in the panel, the Delete key is no longer about the whole widget.
    let id = studio.declarations.selected();
    let id = id.ok_or(GraphError::Unresolved)?;
    drop(studio.update(Message::Declare(Act::Select(id))));
    say(&mut studio, WidgetMsg::Open(root));
    drop(studio.update(Message::Declare(Act::DeletePicked)));
    assert!(held(&studio).is_ok());

    say(&mut studio, WidgetMsg::Pick(WidgetPick::Class));
    say(&mut studio, WidgetMsg::Add(WidgetClass::VBox));
    assert_eq!(studio.contents.widget.picking, None);
    let list = chosen(&studio)?.id;
    assert_eq!(chosen(&studio)?.class, WidgetClass::VBox);
    write(&mut studio, WidgetTyped::Name, "List");
    say(&mut studio, WidgetMsg::Add(WidgetClass::Button));
    write(&mut studio, WidgetTyped::Name, "Play");
    say(&mut studio, WidgetMsg::Duplicate);
    assert_eq!(names(&studio)?, ["Root", "List", "Play", "Play2"]);
    assert_eq!(&*chosen(&studio)?.name, "Play2");

    say(&mut studio, WidgetMsg::Shift(true));
    assert_eq!(names(&studio)?, ["Root", "List", "Play2", "Play"]);
    say(&mut studio, WidgetMsg::Reparent(root));
    assert_eq!(chosen(&studio)?.parent, Some(root));
    say(&mut studio, WidgetMsg::Remove);
    assert_eq!(names(&studio)?, ["Root", "List", "Play"]);
    assert_eq!(chosen(&studio)?.id, root);

    drop(studio.update(Message::Undo));
    assert_eq!(names(&studio)?, ["Root", "List", "Play", "Play2"]);
    drop(studio.update(Message::Redo));
    assert_eq!(names(&studio)?, ["Root", "List", "Play"]);

    // A name another control under the same parent has stays typed, with why.
    say(&mut studio, WidgetMsg::Open(list));
    say(&mut studio, WidgetMsg::Add(WidgetClass::Label));
    write(&mut studio, WidgetTyped::Name, "Play");
    assert!(studio.declarations.error.is_some());
    let typed = Some((WidgetTyped::Name, String::from("Play")));
    assert_eq!(studio.contents.widget.typed, typed);
    Ok(())
}

#[test]
fn the_properties_of_a_control_are_set_from_the_inspector() -> Result<(), GraphError> {
    let mut studio = made()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Function))));
    let function = studio.declarations.selected();
    let function = function.ok_or(GraphError::Unresolved)?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Widget))));
    say(&mut studio, WidgetMsg::Add(WidgetClass::Button));
    let button = chosen(&studio)?.id;

    say(&mut studio, WidgetMsg::Preset([0.0, 0.0, 1.0, 1.0]));
    let number = |value: f64| visual::graph::Float::new(value).ok_or(GraphError::Unresolved);
    let full = Edges {
        right: number(1.0)?,
        bottom: number(1.0)?,
        ..Edges::default()
    };
    assert_eq!(chosen(&studio)?.anchors, full);
    write(&mut studio, WidgetTyped::Anchor(WidgetSide::Left), "0.25");
    write(&mut studio, WidgetTyped::Offset(WidgetSide::Top), "-12");
    write(&mut studio, WidgetTyped::Width, "120");
    write(&mut studio, WidgetTyped::Height, "32");
    write(&mut studio, WidgetTyped::Text, "Play game");
    write(&mut studio, WidgetTyped::Variation, "Primary");
    say(
        &mut studio,
        WidgetMsg::Sizing(super::super::WidgetAxis::Horizontal, Sizing::ShrinkCenter),
    );
    say(
        &mut studio,
        WidgetMsg::Expand(super::super::WidgetAxis::Vertical, true),
    );
    say(&mut studio, WidgetMsg::Visible(false));
    say(
        &mut studio,
        WidgetMsg::Focus(WidgetSide::Bottom, Some(button)),
    );
    let handled = WidgetMsg::Handler(WidgetSignal::Pressed, Some(function));
    say(&mut studio, handled);

    let node = chosen(&studio)?;
    assert_eq!(node.anchors.left, number(0.25)?);
    assert_eq!(node.offsets.top, number(-12.0)?);
    assert_eq!(node.minimum.width, number(120.0)?);
    assert_eq!(node.minimum.height, number(32.0)?);
    assert_eq!((&*node.text, &*node.variation), ("Play game", "Primary"));
    assert_eq!(node.horizontal.sizing, Sizing::ShrinkCenter);
    assert!(node.vertical.expand && !node.visible);
    assert_eq!(node.focus.bottom, Some(button));
    assert_eq!(node.handlers.get(&WidgetSignal::Pressed), Some(&function));
    drop(studio.update(Message::Undo));
    assert!(chosen(&studio)?.handlers.is_empty());

    // What is not a number stays typed, and nothing changes.
    write(&mut studio, WidgetTyped::Width, "wide");
    assert!(studio.declarations.error.is_some());
    assert_eq!(chosen(&studio)?.minimum.width, number(120.0)?);

    // Going on to another control applies what was typed to the one it was about.
    say(
        &mut studio,
        WidgetMsg::Type(WidgetTyped::Text, "Quit".into()),
    );
    say(&mut studio, WidgetMsg::Open(PartId(1)));
    assert_eq!(chosen(&studio)?.id, PartId(1));
    let changed = held(&studio)?.node(button).map(|node| &*node.text);
    assert_eq!(changed, Some("Quit"));
    Ok(())
}

#[test]
fn a_widget_of_the_project_is_added_as_a_child_and_never_holds_itself() -> Result<(), GraphError> {
    let shown = |studio: &Studio| {
        let held = studio.content().map(|held| held.id);
        held.ok_or(GraphError::Unresolved)
    };
    let labels = |studio: &Studio| {
        let found = studio.nestable().into_iter();
        found.map(|held| held.label).collect::<Vec<_>>()
    };
    let mut studio = made()?;
    let card = shown(&studio)?;
    // A widget alone has none to hold.
    assert!(labels(&studio).is_empty());
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Widget))));
    drop(studio.update(Message::Search(String::new())));
    let screen = shown(&studio)?;
    assert_ne!(screen, card);

    let [offered] = studio
        .nestable()
        .try_into()
        .map_err(|_| GraphError::Unresolved)?;
    assert_eq!(offered.of.symbol, card);
    say(&mut studio, WidgetMsg::Nest(offered.of));
    let node = chosen(&studio)?;
    assert_eq!((node.widget, node.parent), (Some(card), Some(PartId(1))));
    let instance = node.id;
    // It holds no controls of its own.
    say(&mut studio, WidgetMsg::Add(WidgetClass::Label));
    assert!(studio.declarations.error.is_some());
    assert_eq!(held(&studio)?.nodes.len(), 2);

    // The one held is not offered what holds it.
    drop(studio.update(Message::Declare(Act::Select(card))));
    drop(studio.update(Message::Search(String::new())));
    assert_eq!(shown(&studio)?, card);
    assert!(labels(&studio).is_empty());

    drop(studio.update(Message::Declare(Act::Select(screen))));
    drop(studio.update(Message::Search(String::new())));
    drop(studio.update(Message::Undo));
    assert!(held(&studio)?.node(instance).is_none());
    Ok(())
}
