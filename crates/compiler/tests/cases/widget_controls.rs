//! The controls past the first nine: each made by direct calls, their signals,
//! what a widget refuses of them, and how a document writes them.

use super::{add, compiled, connect, holds, menu, refused, set, text};
use crate::support::{Fixture, Made, Outcome, port};
use compiler::Reason;
use visual::authoring::Refactor;
use visual::document::{SCHEMA_VERSION, decode, encode};
use visual::graph::{Float, Literal, SymbolId};
use visual::semantic::{
    Margins, PartId, ScrollBar, ValueRange, WidgetClass, WidgetEdit, WidgetProperty, WidgetSignal,
};

fn real(value: f64) -> Made<Float> {
    Ok(Float::new(value).ok_or("not finite")?)
}

fn span(minimum: f64, maximum: f64, value: f64) -> Made<ValueRange> {
    Ok(ValueRange {
        minimum: real(minimum)?,
        maximum: real(maximum)?,
        value: real(value)?,
    })
}

/// A class, what only it says, and what its emitted text has to hold.
type Case = (WidgetClass, Vec<WidgetProperty>, Vec<&'static str>);

/// A control of each new class.
fn every_class() -> Made<Vec<Case>> {
    let margins = Margins {
        left: 4,
        top: 0,
        right: 6,
        bottom: 8,
    };
    let text = |held: &str| WidgetProperty::Text(held.into());
    Ok(vec![
        (
            WidgetClass::Grid,
            vec![WidgetProperty::Columns(3)],
            vec!["GridContainer::new_alloc()", "set_columns(3);"],
        ),
        (
            WidgetClass::Scroll,
            vec![
                WidgetProperty::Bars(ScrollBar::Disabled, ScrollBar::Always),
                WidgetProperty::FollowFocus(true),
            ],
            vec![
                "ScrollContainer::new_alloc()",
                "set_horizontal_scroll_mode(godot::classes::scroll_container::ScrollMode::DISABLED);",
                "set_vertical_scroll_mode(godot::classes::scroll_container::ScrollMode::SHOW_ALWAYS);",
                "set_follow_focus(true);",
            ],
        ),
        (
            WidgetClass::HSlider,
            vec![
                WidgetProperty::Values(span(0.0, 1.0, 0.5)?),
                WidgetProperty::Step(Some(real(0.1)?)),
            ],
            vec![
                "HSlider::new_alloc()",
                "set_step(f64::from_bits(4591870180066957722));",
                "set_value(f64::from_bits(4602678819172646912));",
            ],
        ),
        (
            WidgetClass::VSlider,
            vec![WidgetProperty::Values(span(1.0, 9.0, 2.0)?)],
            vec!["VSlider::new_alloc()", "set_max(9.0_f64);"],
        ),
        (
            WidgetClass::CheckBox,
            vec![text("Vsync")],
            vec!["CheckBox::new_alloc()", "set_text(\"Vsync\");"],
        ),
        (
            WidgetClass::CheckButton,
            vec![text("Music")],
            vec!["CheckButton::new_alloc()", "set_text(\"Music\");"],
        ),
        (
            WidgetClass::Tab,
            Vec::new(),
            vec!["TabContainer::new_alloc()"],
        ),
        (
            WidgetClass::NinePatch,
            vec![WidgetProperty::Margins(margins)],
            vec![
                "NinePatchRect::new_alloc()",
                "set_patch_margin(godot::builtin::Side::LEFT, 4);",
                "set_patch_margin(godot::builtin::Side::RIGHT, 6);",
                "set_patch_margin(godot::builtin::Side::BOTTOM, 8);",
            ],
        ),
        (
            WidgetClass::RichText,
            vec![text("[b]Gold[/b]")],
            vec![
                "RichTextLabel::new_alloc()",
                "set_use_bbcode(true);",
                "set_text(\"[b]Gold[/b]\");",
            ],
        ),
        (
            WidgetClass::LineEdit,
            vec![WidgetProperty::Placeholder("Name".into())],
            vec!["LineEdit::new_alloc()", "set_placeholder(\"Name\");"],
        ),
        (
            WidgetClass::Option,
            vec![WidgetProperty::Items(vec!["Low".into(), "High".into()])],
            vec![
                "OptionButton::new_alloc()",
                "add_item(\"Low\");",
                "add_item(\"High\");",
            ],
        ),
    ])
}

#[test]
fn each_new_class_of_control_is_made_with_what_it_says() -> Outcome {
    for (class, properties, expected) in every_class()? {
        let mut fixture = Fixture::new(0xa1)?;
        let held = menu(&mut fixture)?;
        let node = add(&mut fixture, held.widget, held.root, class)?;
        for property in properties {
            set(&mut fixture, held.widget, node, property)?;
        }
        let generated = compiled(&fixture)?;
        holds(text(&generated, "src/classes.rs")?, &expected);
    }
    Ok(())
}

#[test]
fn a_page_of_tabs_is_given_its_title_once_it_is_in_them() -> Outcome {
    let mut fixture = Fixture::new(0xa2)?;
    let held = menu(&mut fixture)?;
    let tabs = add(&mut fixture, held.widget, held.root, WidgetClass::Tab)?;
    add(&mut fixture, held.widget, tabs, WidgetClass::Panel)?;
    let second = add(&mut fixture, held.widget, tabs, WidgetClass::Panel)?;
    let title = WidgetProperty::Title("Audio".into());
    set(&mut fixture, held.widget, second, title.clone())?;
    let generated = compiled(&fixture)?;
    holds(
        text(&generated, "src/classes.rs")?,
        &[".set_tab_title(1, \"Audio\");"],
    );

    // Only a page has one, and it stays behind when the page leaves.
    assert!(set(&mut fixture, held.widget, held.list, title).is_err());
    let edit = WidgetEdit::Reparent {
        node: second,
        parent: held.root,
        at: None,
    };
    fixture.commit(&Refactor::EditWidget {
        id: held.widget,
        edit,
    })?;
    let generated = compiled(&fixture)?;
    assert!(!text(&generated, "src/classes.rs")?.contains("set_tab_title"));
    Ok(())
}

#[test]
fn what_a_class_cannot_hold_is_refused_and_changes_nothing() -> Outcome {
    let mut fixture = Fixture::new(0xa3)?;
    let held = menu(&mut fixture)?;
    let id = held.widget;
    let scroll = add(&mut fixture, id, held.root, WidgetClass::Scroll)?;
    add(&mut fixture, id, scroll, WidgetClass::VBox)?;
    let grid = add(&mut fixture, id, held.root, WidgetClass::Grid)?;
    let slider = add(&mut fixture, id, held.root, WidgetClass::HSlider)?;
    let check = add(&mut fixture, id, held.root, WidgetClass::CheckBox)?;
    let before = fixture.authoring.symbols().content(id).cloned();
    assert!(add(&mut fixture, id, scroll, WidgetClass::Label).is_err());
    let refused = [
        (grid, WidgetProperty::Columns(0)),
        (held.list, WidgetProperty::Columns(2)),
        (held.list, WidgetProperty::FollowFocus(true)),
        (slider, WidgetProperty::Values(span(2.0, 2.0, 2.0)?)),
        (slider, WidgetProperty::Step(Some(real(-1.0)?))),
        (check, WidgetProperty::Toggle(true)),
        (check, WidgetProperty::Items(vec!["A".into()])),
        (grid, WidgetProperty::Placeholder("Name".into())),
        (
            grid,
            WidgetProperty::Margins(Margins {
                left: 1,
                ..Margins::default()
            }),
        ),
    ];
    for (node, property) in refused {
        let told = property.clone();
        assert!(set(&mut fixture, id, node, property).is_err(), "{told:?}");
    }
    assert_eq!(fixture.authoring.symbols().content(id), before.as_ref());
    Ok(())
}

/// The functions of each new signal, connected to the control that emits it.
fn heard(fixture: &mut Fixture, id: SymbolId, root: PartId) -> Outcome {
    let count = || vec![port("at", Literal::Integer(0))];
    let words = || vec![port("text", Literal::Text("".into()))];
    let flag = vec![port("on", Literal::Boolean(false))];
    let number = vec![port("value", Literal::Float(Float::ZERO))];
    let cases = [
        (WidgetClass::Option, WidgetSignal::ItemSelected, count()),
        (WidgetClass::LineEdit, WidgetSignal::TextChanged, words()),
        (WidgetClass::LineEdit, WidgetSignal::TextSubmitted, words()),
        (WidgetClass::Tab, WidgetSignal::TabChanged, count()),
        (WidgetClass::CheckBox, WidgetSignal::Toggled, flag),
        (WidgetClass::VSlider, WidgetSignal::ValueChanged, number),
    ];
    for (at, (class, signal, inputs)) in cases.into_iter().enumerate() {
        let node = add(fixture, id, root, class)?;
        let name = ["heard_", &at.to_string()].concat();
        let function = fixture.function(&name, inputs, Vec::new())?;
        let handled = WidgetProperty::Handler(signal, Some(function.id));
        set(fixture, id, node, handled)?;
    }
    Ok(())
}

#[test]
fn the_signals_of_the_new_classes_take_the_parameter_the_engine_gives() -> Outcome {
    let mut fixture = Fixture::new(0xa4)?;
    let held = menu(&mut fixture)?;
    heard(&mut fixture, held.widget, held.root)?;
    let generated = compiled(&fixture)?;
    holds(
        text(&generated, "src/classes.rs")?,
        &[
            "\"item_selected\"",
            "\"text_changed\"",
            "\"text_submitted\"",
            "\"tab_changed\"",
            "\"toggled\"",
            "\"value_changed\"",
        ],
    );

    // A function of the wrong parameter is told where it is connected.
    let mut fixture = Fixture::new(0xa5)?;
    let held = menu(&mut fixture)?;
    let node = add(&mut fixture, held.widget, held.root, WidgetClass::Option)?;
    let flag = vec![port("on", Literal::Boolean(false))];
    let function = fixture.function("wrong", flag, Vec::new())?;
    connect(
        &mut fixture,
        &held,
        node,
        (WidgetSignal::ItemSelected, function.id),
    )?;
    let refusal = refused(&fixture)?;
    assert!(
        matches!(refusal.reason, Reason::Widget { node: at, .. } if at == node.0),
        "{refusal}"
    );
    Ok(())
}

#[test]
fn a_document_writes_and_reads_the_new_controls_in_the_newest_schema() -> Outcome {
    let mut fixture = Fixture::new(0xa6)?;
    let held = menu(&mut fixture)?;
    let first = fixture.authoring.snapshot().map_err(|_| "no snapshot")?;
    assert!(first.schema() < SCHEMA_VERSION);
    let tabs = add(&mut fixture, held.widget, held.root, WidgetClass::Tab)?;
    let page = add(&mut fixture, held.widget, tabs, WidgetClass::Panel)?;
    let title = WidgetProperty::Title("Two words".into());
    set(&mut fixture, held.widget, page, title)?;
    for (class, properties, _) in every_class()? {
        let node = add(&mut fixture, held.widget, held.root, class)?;
        for property in properties {
            set(&mut fixture, held.widget, node, property)?;
        }
    }
    let document = fixture.authoring.snapshot().map_err(|_| "no snapshot")?;
    assert_eq!(document.schema(), SCHEMA_VERSION);
    let written = encode(&document).map_err(|_| "it does not encode")?;
    let read = decode(&written).map_err(|_| "it does not decode")?;
    let id = held.widget;
    assert_eq!(read.symbols.content(id), document.symbols.content(id));
    assert_eq!(encode(&read).map_err(|_| "it does not encode")?, written);

    // An earlier schema cannot say any of it.
    let older = written.replacen(" 20", " 19", 1);
    assert_ne!(older, written);
    assert!(decode(&older).is_err());
    Ok(())
}

#[test]
fn a_control_starts_in_the_state_it_is_given() -> Outcome {
    let mut fixture = Fixture::new(0xa7)?;
    let held = menu(&mut fixture)?;
    let id = held.widget;
    let check = add(&mut fixture, id, held.root, WidgetClass::CheckBox)?;
    let hold = add(&mut fixture, id, held.root, WidgetClass::Button)?;
    let quality = add(&mut fixture, id, held.root, WidgetClass::Option)?;
    let tabs = add(&mut fixture, id, held.root, WidgetClass::Tab)?;
    let first = add(&mut fixture, id, tabs, WidgetClass::Panel)?;
    let second = add(&mut fixture, id, tabs, WidgetClass::Panel)?;
    let items =
        |held: &[&str]| WidgetProperty::Items(held.iter().map(|item| Box::from(*item)).collect());
    // Only what stays down, an option that is there and a page of its own.
    assert!(set(&mut fixture, id, hold, WidgetProperty::Pressed(true)).is_err());
    assert!(set(&mut fixture, id, tabs, WidgetProperty::Pressed(true)).is_err());
    set(&mut fixture, id, quality, items(&["Low", "Mid", "High"]))?;
    assert!(set(&mut fixture, id, quality, WidgetProperty::Selected(3)).is_err());
    assert!(set(&mut fixture, id, check, WidgetProperty::Selected(1)).is_err());
    let stranger = WidgetProperty::CurrentTab(Some(check));
    assert!(set(&mut fixture, id, tabs, stranger).is_err());
    let elsewhere = WidgetProperty::CurrentTab(Some(second));
    assert!(set(&mut fixture, id, check, elsewhere.clone()).is_err());

    set(&mut fixture, id, check, WidgetProperty::Pressed(true))?;
    set(&mut fixture, id, hold, WidgetProperty::Toggle(true))?;
    set(&mut fixture, id, hold, WidgetProperty::Pressed(true))?;
    set(&mut fixture, id, quality, WidgetProperty::Selected(2))?;
    set(&mut fixture, id, tabs, elsewhere)?;
    let generated = compiled(&fixture)?;
    let classes = text(&generated, "src/classes.rs")?;
    let local = |node: PartId, call: &str| ["c", &node.0.to_string(), ".", call].concat();
    let expected = [
        local(check, "set_pressed_no_signal(true);"),
        local(hold, "set_pressed_no_signal(true);"),
        local(quality, "select(2);"),
        local(tabs, "set_current_tab(1);"),
    ];
    holds(classes, &expected.each_ref().map(String::as_str));
    // The engine takes each once what it is about is there.
    let at = |call: &str| classes.find(call).ok_or("a call is missing");
    assert!(at(&local(hold, "set_toggle_mode(true);"))? < at(&expected[1])?);
    assert!(at("add_item(\"High\");")? < at(&expected[2])?);
    assert!(
        at(&local(
            tabs,
            &["add_child(&c", &second.0.to_string(), ");"].concat()
        ))? < at(&expected[3])?
    );

    let document = fixture.authoring.snapshot().map_err(|_| "no snapshot")?;
    let written = encode(&document).map_err(|_| "it does not encode")?;
    let read = decode(&written).map_err(|_| "it does not decode")?;
    assert_eq!(read.symbols.content(id), document.symbols.content(id));

    // The chosen option stays the chosen one, and the first takes its place
    // when it goes.
    let selected = |fixture: &Fixture| -> Made<u32> {
        let node = fixture.authoring.symbols().content(id);
        let node = node.and_then(|held| held.widget()?.node(quality));
        Ok(node.ok_or("no options")?.settings.selected)
    };
    set(&mut fixture, id, quality, items(&["Mid", "High"]))?;
    assert_eq!(selected(&fixture)?, 1);
    set(&mut fixture, id, quality, items(&["Mid", "Higher"]))?;
    assert_eq!(selected(&fixture)?, 1);
    set(&mut fixture, id, quality, items(&["Mid"]))?;
    assert_eq!(selected(&fixture)?, 0);

    // A button that no longer stays down starts up, and a page that leaves is
    // not the one shown.
    set(&mut fixture, id, hold, WidgetProperty::Toggle(false))?;
    let edit = WidgetEdit::Reparent {
        node: second,
        parent: held.root,
        at: None,
    };
    fixture.commit(&Refactor::EditWidget { id, edit })?;
    let generated = compiled(&fixture)?;
    let classes = text(&generated, "src/classes.rs")?;
    assert!(!classes.contains(&local(hold, "set_pressed_no_signal")));
    assert!(!classes.contains("set_current_tab"));

    // A copy of the pages starts on its own page.
    set(
        &mut fixture,
        id,
        tabs,
        WidgetProperty::CurrentTab(Some(first)),
    )?;
    let edit = WidgetEdit::Duplicate { node: tabs };
    let made = fixture.commit(&Refactor::EditWidget { id, edit })?;
    let copy = made.part.ok_or("nothing was copied")?;
    let widget = fixture.authoring.symbols().content(id);
    let widget = widget.and_then(|held| held.widget()).ok_or("no widget")?;
    let shown = widget.node(copy).and_then(|held| held.settings.tab);
    let shown = shown.and_then(|page| widget.node(page)).ok_or("no page")?;
    assert_eq!(shown.parent, Some(copy));
    Ok(())
}
