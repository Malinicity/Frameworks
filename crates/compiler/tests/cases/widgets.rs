//! Widget trees as the controls a class makes of itself.

use super::support::{Fixture, Made, Outcome, port};
use compiler::{Export, Generated, Input, Origin, Reason, Refusal, compile};
use visual::authoring::Refactor;
use visual::catalog::{Availability, Catalog, Owner};
use visual::graph::{DataType, Float, Literal, Pin, SymbolId};
use visual::semantic::{
    Edges, FocusMode, Holding, MouseFilter, NativeSort, PartId, SizeFlags, Sizing, TextAlign,
    TextValign, TextureFile, ThemeFile, ValueRange, WidgetClass, WidgetEdit, WidgetProperty,
    WidgetSide, WidgetSignal,
};

#[path = "widget_animations.rs"]
mod animations;
#[path = "widget_controls.rs"]
mod controls;
#[path = "item_grid.rs"]
mod grid;

fn owner(name: &str, holding: Holding, lineage: &[&str]) -> Owner {
    Owner {
        name: name.into(),
        sort: NativeSort::Class,
        holding,
        lineage: lineage.iter().map(|held| Box::from(*held)).collect(),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "".into(),
        members: Vec::new(),
    }
}

fn engine() -> Made<Catalog> {
    let control = ["CanvasItem", "Node", "Object"];
    let owners = Vec::from([
        owner("Control", Holding::Identity, &control),
        owner("Node2D", Holding::Identity, &control),
        owner(
            "InputEvent",
            Holding::Counted,
            &["Resource", "RefCounted", "Object"],
        ),
    ]);
    Ok(Catalog::new("4.8", owners, Vec::new()).ok_or("the catalog is not well formed")?)
}

fn taken(fixture: &mut Fixture, name: &str) -> Made<SymbolId> {
    let offer = engine()?.offer_class(name).ok_or("no class")?;
    fixture.declare(&Refactor::Take(Box::new(offer)))
}

fn class_of(fixture: &mut Fixture, name: &str, base: SymbolId) -> Made<SymbolId> {
    let class = fixture.class(name)?;
    fixture.commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    Ok(class)
}

struct Menu {
    widget: SymbolId,
    root: PartId,
    list: PartId,
    play: PartId,
    quit: PartId,
}

fn add(fixture: &mut Fixture, id: SymbolId, parent: PartId, class: WidgetClass) -> Made<PartId> {
    let edit = WidgetEdit::Add {
        parent,
        at: None,
        class,
    };
    let made = fixture.commit(&Refactor::EditWidget { id, edit })?;
    Ok(made.part.ok_or("nothing was added")?)
}

fn set(fixture: &mut Fixture, id: SymbolId, node: PartId, property: WidgetProperty) -> Outcome {
    let edit = WidgetEdit::Set { node, property };
    fixture.commit(&Refactor::EditWidget { id, edit })?;
    Ok(())
}

fn connect(
    fixture: &mut Fixture,
    menu: &Menu,
    node: PartId,
    (signal, function): (WidgetSignal, SymbolId),
) -> Outcome {
    let handled = WidgetProperty::Handler(signal, Some(function));
    set(fixture, menu.widget, node, handled)
}

/// A widget with a box of two buttons.
fn menu(fixture: &mut Fixture) -> Made<Menu> {
    let widget = fixture.declare(&Refactor::CreateWidget)?;
    let held = fixture.authoring.symbols().content(widget);
    let held = held.and_then(|held| held.widget()).ok_or("no widget")?;
    let root = held.nodes.first().ok_or("no root")?.id;
    let list = add(fixture, widget, root, WidgetClass::VBox)?;
    let play = add(fixture, widget, list, WidgetClass::Button)?;
    let quit = add(fixture, widget, list, WidgetClass::Button)?;
    set(fixture, widget, play, WidgetProperty::Text("Play".into()))?;
    Ok(Menu {
        widget,
        root,
        list,
        play,
        quit,
    })
}

fn compiled(fixture: &Fixture) -> Made<Generated> {
    let catalog = engine()?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    Ok(compile(&input.against(Some(&catalog)))?)
}

fn refused(fixture: &Fixture) -> Made<Refusal> {
    let catalog = engine()?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let Err(told) = compile(&input.against(Some(&catalog))) else {
        return Err("it was accepted".into());
    };
    Ok(told.all().first().ok_or("nothing was said")?.clone())
}

fn text<'g>(generated: &'g Generated, path: &str) -> Made<&'g str> {
    let found = generated.files.iter().find(|file| file.path == path);
    Ok(&found.ok_or("no such file")?.text)
}

fn has(generated: &Generated, class: &str, method: &str) -> bool {
    generated.api.iter().any(|export| {
        matches!(export, Export::Method { class: held, name, .. } if held == class && name == method)
    })
}

fn holds(text: &str, lines: &[&str]) {
    for line in lines {
        assert!(text.contains(line), "missing `{line}` in:\n{text}");
    }
}

#[test]
fn a_widget_that_calls_no_method_is_a_class_of_its_own() -> Outcome {
    let mut fixture = Fixture::new(0x90)?;
    let menu = menu(&mut fixture)?;
    let pressed = fixture.function("on_play", Vec::new(), Vec::new())?;
    connect(
        &mut fixture,
        &menu,
        menu.play,
        (WidgetSignal::Pressed, pressed.id),
    )?;
    let far = Edges {
        right: Float::new(1.0).ok_or("not finite")?,
        bottom: Float::new(1.0).ok_or("not finite")?,
        ..Edges::default()
    };
    set(
        &mut fixture,
        menu.widget,
        menu.list,
        WidgetProperty::Anchors(far),
    )?;
    let grow = SizeFlags {
        sizing: Sizing::Fill,
        expand: true,
    };
    set(
        &mut fixture,
        menu.widget,
        menu.quit,
        WidgetProperty::Vertical(grow),
    )?;
    let down = WidgetProperty::Focus(WidgetSide::Bottom, Some(menu.quit));
    set(&mut fixture, menu.widget, menu.play, down)?;

    let generated = compiled(&fixture)?;
    let classes = text(&generated, "src/classes.rs")?;
    holds(
        classes,
        &[
            "#[class(init, base=Control, rename=Widget)]",
            "godot::classes::VBoxContainer::new_alloc()",
            "godot::classes::Button::new_alloc()",
            "set_name(\"Button2\")",
            "set_text(\"Play\")",
            "set_anchor_ex(godot::builtin::Side::RIGHT, 1.0_f64 as f32)",
            "set_v_size_flags(godot::classes::control::SizeFlags::FILL | godot::classes::control::SizeFlags::EXPAND)",
            "set_focus_neighbor(godot::builtin::Side::BOTTOM",
            "support::connect(&",
            "\"pressed\"",
            "Callable::from_object_method(this, \"widget_0\")",
            "rename = Construction",
        ],
    );
    for absent in ["set_offset", "set_visible", "set_h_size_flags", "tres"] {
        assert!(!classes.contains(absent), "`{absent}` in:\n{classes}");
    }
    assert!(generated.api.contains(&Export::Class {
        name: "Widget".into(),
        parent: "Control".into(),
    }));
    for method in ["widget_0", "Construction"] {
        assert!(has(&generated, "Widget", method), "{:?}", generated.api);
    }
    Ok(())
}

#[test]
fn a_widget_that_calls_methods_is_built_by_their_class() -> Outcome {
    let mut fixture = Fixture::new(0x91)?;
    let menu = menu(&mut fixture)?;
    let control = taken(&mut fixture, "Control")?;
    let hud = class_of(&mut fixture, "Hud", control)?;
    let play = fixture.method(hud, "on_play", Vec::new(), Vec::new())?;
    let flag = vec![port("on", Literal::Boolean(false))];
    let mute = fixture.method(hud, "on_mute", flag, Vec::new())?;
    let event = taken(&mut fixture, "InputEvent")?;
    let event = vec![port("event", Literal::default_of(DataType::Object(event)))];
    let input = fixture.method(hud, "on_input", event, Vec::new())?;
    connect(
        &mut fixture,
        &menu,
        menu.play,
        (WidgetSignal::Pressed, play.id),
    )?;
    connect(
        &mut fixture,
        &menu,
        menu.quit,
        (WidgetSignal::Toggled, mute.id),
    )?;
    connect(
        &mut fixture,
        &menu,
        menu.root,
        (WidgetSignal::GuiInput, input.id),
    )?;

    let generated = compiled(&fixture)?;
    let classes = text(&generated, "src/classes.rs")?;
    holds(
        classes,
        &[
            "rename=Hud)]",
            "\"toggled\"",
            "\"gui_input\"",
            "widget_0",
            "widget_1",
            "widget_2",
        ],
    );
    assert!(!classes.contains("rename=Widget"), "{classes}");
    assert!(has(&generated, "Hud", "widget_2"), "{:?}", generated.api);
    Ok(())
}

#[test]
fn clipping_a_tooltip_and_how_input_is_taken_are_given_by_direct_calls() -> Outcome {
    let mut fixture = Fixture::new(0x98)?;
    let menu = menu(&mut fixture)?;
    let plain = compiled(&fixture)?;
    let plain = text(&plain, "src/classes.rs")?;
    for absent in [
        "set_clip_contents",
        "set_tooltip_text",
        "set_mouse_filter",
        "set_focus_mode",
    ] {
        assert!(!plain.contains(absent), "`{absent}` in:\n{plain}");
    }
    for (node, property) in [
        (menu.list, WidgetProperty::Clip(true)),
        (menu.play, WidgetProperty::Tooltip("Start \"now\"".into())),
        (menu.play, WidgetProperty::Mouse(Some(MouseFilter::Pass))),
        (menu.quit, WidgetProperty::FocusMode(Some(FocusMode::Never))),
        (menu.root, WidgetProperty::Mouse(Some(MouseFilter::Ignore))),
    ] {
        set(&mut fixture, menu.widget, node, property)?;
    }
    let generated = compiled(&fixture)?;
    holds(
        text(&generated, "src/classes.rs")?,
        &[
            "set_clip_contents(true);",
            "set_tooltip_text(\"Start \\\"now\\\"\");",
            "set_mouse_filter(godot::classes::control::MouseFilter::PASS);",
            "set_mouse_filter(godot::classes::control::MouseFilter::IGNORE);",
            "set_focus_mode(godot::classes::control::FocusMode::NONE);",
        ],
    );
    Ok(())
}

#[test]
fn text_is_drawn_where_a_control_says() -> Outcome {
    let mut fixture = Fixture::new(0x99)?;
    let menu = menu(&mut fixture)?;
    let title = add(&mut fixture, menu.widget, menu.list, WidgetClass::Label)?;
    for (node, property) in [
        (title, WidgetProperty::TextAlign(Some(TextAlign::Center))),
        (title, WidgetProperty::TextValign(Some(TextValign::Bottom))),
        (menu.play, WidgetProperty::TextAlign(Some(TextAlign::Right))),
    ] {
        set(&mut fixture, menu.widget, node, property)?;
    }
    let generated = compiled(&fixture)?;
    holds(
        text(&generated, "src/classes.rs")?,
        &[
            "set_horizontal_alignment(godot::global::HorizontalAlignment::CENTER);",
            "set_vertical_alignment(godot::global::VerticalAlignment::BOTTOM);",
            "set_text_alignment(godot::global::HorizontalAlignment::RIGHT);",
        ],
    );
    // A button has no vertical alignment of its own.
    let refused = WidgetProperty::TextValign(Some(TextValign::Top));
    assert!(set(&mut fixture, menu.widget, menu.play, refused).is_err());
    Ok(())
}

#[test]
fn a_toggle_a_texture_and_values_are_given_by_direct_calls() -> Outcome {
    let mut fixture = Fixture::new(0x96)?;
    let menu = menu(&mut fixture)?;
    let face = add(
        &mut fixture,
        menu.widget,
        menu.root,
        WidgetClass::TextureRect,
    )?;
    let bar = add(
        &mut fixture,
        menu.widget,
        menu.root,
        WidgetClass::ProgressBar,
    )?;
    let real = |value| Float::new(value).ok_or("not finite");
    let texture = TextureFile {
        uid: "uid://c0ffee".into(),
        path: "res://art/face.png".into(),
    };
    let values = ValueRange {
        minimum: real(0.0)?,
        maximum: real(250.0)?,
        value: real(62.0)?,
    };
    let theme = ThemeFile {
        uid: "".into(),
        path: "res://ui/menu.tres".into(),
    };
    for (node, property) in [
        (menu.play, WidgetProperty::Toggle(true)),
        (face, WidgetProperty::Texture(Some(texture))),
        (bar, WidgetProperty::Values(values)),
        (menu.root, WidgetProperty::Theme(Some(theme))),
    ] {
        set(&mut fixture, menu.widget, node, property)?;
    }
    let generated = compiled(&fixture)?;
    holds(
        text(&generated, "src/classes.rs")?,
        &[
            "set_toggle_mode(true);",
            "text_to_id(\"uid://c0ffee\")",
            "\"res://art/face.png\"",
            "try_load::<godot::classes::Texture2D>(place)",
            ".set_texture(&texture),",
            "\"Frameworks: the project has no texture res://art/face.png\"",
            "set_min(0.0_f64);",
            "set_max(250.0_f64);",
            "set_value(62.0_f64);",
            "try_load::<godot::classes::Theme>(place)",
            ".set_theme(&theme),",
            "\"Frameworks: the project has no theme res://ui/menu.tres\"",
        ],
    );
    Ok(())
}

#[test]
fn a_handler_that_does_not_fit_its_signal_is_refused_at_its_control() -> Outcome {
    let value = || vec![port("on", Literal::Boolean(false))];
    let cases = [
        (WidgetSignal::Pressed, value(), Vec::new()),
        (WidgetSignal::Toggled, Vec::new(), Vec::new()),
        (
            WidgetSignal::Toggled,
            vec![port("count", Literal::Integer(0))],
            Vec::new(),
        ),
        (WidgetSignal::Pressed, Vec::new(), value()),
    ];
    for (signal, inputs, outputs) in cases {
        let mut fixture = Fixture::new(0x92)?;
        let menu = menu(&mut fixture)?;
        let gives = !outputs.is_empty();
        let mut function = fixture.function("handle", inputs, outputs)?;
        if gives {
            let ret = fixture.returns(&mut function)?;
            let from = (function.entry, Pin::Next);
            fixture.connect_in(function.graph, from, (ret, Pin::Enter))?;
            let value = fixture.literal_in(function.graph, Literal::Boolean(true))?;
            let result = fixture.port_of(function.id, false, 0)?;
            fixture.connect_in(function.graph, (value, Pin::Value), (ret, result))?;
        }
        connect(&mut fixture, &menu, menu.quit, (signal, function.id))?;
        let refusal = refused(&fixture)?;
        assert!(
            matches!(refusal.reason, Reason::Widget { node, .. } if node == menu.quit.0),
            "{signal:?}: {refusal}"
        );
        assert_eq!(refusal.reason.id(), "FC0035");
        let at = Origin::declaration(fixture.authoring.id(), menu.widget);
        assert_eq!(refusal.origin, Some(at));
    }
    Ok(())
}

#[test]
fn a_widget_is_built_by_one_line_of_classes_of_controls() -> Outcome {
    // A class that is no control cannot be the root of a tree of them.
    let mut fixture = Fixture::new(0x93)?;
    let held = menu(&mut fixture)?;
    let flat = taken(&mut fixture, "Node2D")?;
    let flat = class_of(&mut fixture, "Flat", flat)?;
    let play = fixture.method(flat, "on_play", Vec::new(), Vec::new())?;
    connect(
        &mut fixture,
        &held,
        held.play,
        (WidgetSignal::Pressed, play.id),
    )?;
    let refusal = refused(&fixture)?;
    assert!(matches!(refusal.reason, Reason::Widget { .. }), "{refusal}");

    // Two classes that are not one another's cannot both be its class.
    let mut fixture = Fixture::new(0x94)?;
    let held = menu(&mut fixture)?;
    let control = taken(&mut fixture, "Control")?;
    for (node, name, on) in [
        (held.play, "First", "on_first"),
        (held.quit, "Second", "on_second"),
    ] {
        let class = class_of(&mut fixture, name, control)?;
        let on = fixture.method(class, on, Vec::new(), Vec::new())?;
        connect(&mut fixture, &held, node, (WidgetSignal::Pressed, on.id))?;
    }
    let refusal = refused(&fixture)?;
    assert!(
        matches!(refusal.reason, Reason::Widget { node, .. } if node == held.quit.0),
        "{refusal}"
    );

    // A class builds one tree.
    let mut fixture = Fixture::new(0x95)?;
    let first = menu(&mut fixture)?;
    let second = menu(&mut fixture)?;
    let control = taken(&mut fixture, "Control")?;
    let hud = class_of(&mut fixture, "Hud", control)?;
    let play = fixture.method(hud, "on_play", Vec::new(), Vec::new())?;
    for held in [&first, &second] {
        connect(
            &mut fixture,
            held,
            held.play,
            (WidgetSignal::Pressed, play.id),
        )?;
    }
    let refusal = refused(&fixture)?;
    assert!(matches!(refusal.reason, Reason::Widget { .. }), "{refusal}");
    Ok(())
}

/// A widget of one root, called `name`.
fn named(fixture: &mut Fixture, name: &str) -> Made<SymbolId> {
    let id = fixture.declare(&Refactor::CreateWidget)?;
    let name = name.into();
    fixture.commit(&Refactor::Rename { id, name })?;
    Ok(id)
}

fn nest(holder: SymbolId, widget: SymbolId) -> Refactor {
    let edit = WidgetEdit::Nest {
        parent: PartId(1),
        at: None,
        widget,
        name: "Held".into(),
        anchors: Edges::default(),
        offsets: Edges::default(),
    };
    Refactor::EditWidget { id: holder, edit }
}

/// The same of a widget that `of` declares, imported when it is another document.
fn nest_from(holder: SymbolId, of: &Fixture, widget: SymbolId) -> Refactor {
    Refactor::NestWidget {
        id: holder,
        parent: PartId(1),
        at: None,
        of: visual::semantic::Origin {
            document: of.authoring.id(),
            symbol: widget,
        },
        name: "Held".into(),
        anchors: Edges::default(),
        offsets: Edges::default(),
    }
}

#[test]
fn an_instance_of_a_widget_is_made_of_its_class_and_follows_it() -> Outcome {
    let mut fixture = Fixture::new(0x98)?;
    let card = named(&mut fixture, "Card")?;
    let screen = named(&mut fixture, "Screen")?;
    fixture.commit(&nest(screen, card))?;
    // Its identity follows the name of the class.
    let made = |name: &str| ["let made = <crate::classes::", name].concat();
    let generated = compiled(&fixture)?;
    holds(
        text(&generated, "src/classes.rs")?,
        &[
            &made("Card"),
            "(&made);",
            "made.upcast::<godot::classes::Control>();",
            "set_name(\"Held\")",
            "set_anchor_ex(godot::builtin::Side::RIGHT, 0.0_f64 as f32)",
            "set_offset(godot::builtin::Side::BOTTOM, 0.0_f64 as f32)",
        ],
    );

    // It is named by what it is, so another name of it is followed.
    let name = "Tile".into();
    fixture.commit(&Refactor::Rename { id: card, name })?;
    let generated = compiled(&fixture)?;
    holds(text(&generated, "src/classes.rs")?, &[&made("Tile")]);

    // Neither can hold the other round.
    assert!(fixture.commit(&nest(card, screen)).is_err());
    assert!(fixture.commit(&nest(card, card)).is_err());

    // A widget that is gone is told, and nothing is built.
    fixture.commit(&Refactor::Delete(card))?;
    let found = fixture.authoring.diagnostics();
    let gone = |held: &visual::authoring::Diagnostic| held.code.id() == "FW0052";
    assert!(found.iter().any(gone), "{found:?}");
    assert!(compiled(&fixture).is_err());
    Ok(())
}

#[test]
fn a_widget_of_another_document_is_imported_and_cannot_go_round() -> Outcome {
    let mut one = Fixture::new(0x99)?;
    let mut two = Fixture::new(0x9a)?;
    let screen = named(&mut one, "Screen")?;
    let card = named(&mut two, "Card")?;
    // The class is that of the functions the widget calls, and not one of its name.
    let control = taken(&mut two, "Control")?;
    let hud = class_of(&mut two, "Hud", control)?;
    let entered = two.method(hud, "entered", Vec::new(), Vec::new())?;
    let handled = WidgetProperty::Handler(WidgetSignal::MouseEntered, Some(entered.id));
    set(&mut two, card, PartId(1), handled)?;
    one.commit(&nest_from(screen, &two, card))?;
    let catalog = engine()?;
    let built = |one: &Fixture, two: &Fixture| {
        let id = two.authoring.id();
        let input = Input::capture(&one.authoring, |held| {
            (held == id).then_some(&two.authoring)
        });
        input.map(|input| compile(&input.against(Some(&catalog))))
    };
    let generated = built(&one, &two)??;
    let classes = text(&generated, "src/classes.rs")?;
    holds(classes, &["let made = <crate::classes::Hud"]);

    // Each holding the other is told by the compiler, which sees both.
    two.commit(&nest_from(card, &one, screen))?;
    let second = one.authoring.id();
    let first = two.authoring.id();
    let input = Input::capture(&one.authoring, |held| match held {
        held if held == first => Some(&two.authoring),
        held if held == second => Some(&one.authoring),
        _ => None,
    })?;
    let Err(told) = compile(&input.against(Some(&catalog))) else {
        return Err("a widget that holds itself was built".into());
    };
    let told = told.all();
    assert!(
        told.iter()
            .all(|held| matches!(held.reason, Reason::Widget { .. })
                && held.to_string().contains("cannot hold itself")),
        "{told:?}"
    );
    Ok(())
}
