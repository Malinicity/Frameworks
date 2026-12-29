//! The controls past the first nine in a running game: what the engine was
//! given, how it lays them out, what their signals hand to the functions of
//! the class, and what the preview shows of them.

use super::{add, edges, exported, keep, named, ran, set, taken, widget};
use crate::desk::Desk;
use crate::support::{Made, Outcome, port};
use crate::{TURN, catalog, launch, repository, store_of};
use builder::{Profile, ViewSize, install};
use compiler::{Generated, Input, SourceFile, compile};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::graph::{DataType, Float, Literal};
use visual::semantic::{
    Margins, PartId, ScrollBar, TextureFile, ValueRange, WidgetClass, WidgetProperty, WidgetSignal,
};

/// Uses the controls of `Settings` as a player would and says what came of it.
const INSPECTOR: &str = r#"//! Uses the controls of the generated class and says what came of it.
use godot::classes::{
    BaseButton, CheckBox, ClassDb, Control, GradientTexture2D, GridContainer, HSlider, INode,
    LineEdit, NinePatchRect, OptionButton, Range, ResourceSaver, RichTextLabel, ScrollContainer,
    TabContainer,
};
use godot::builtin::Side;
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct ControlsInspector {
    base: Base<Node>,
    frame: i64,
    shown: Option<Gd<Control>>,
}

fn say(parts: &[&str]) {
    godot::global::print(&[parts.join(" ").to_variant()]);
}

fn rect(held: &Gd<Control>) -> String {
    let at = held.get_rect();
    let side = |value: f32| value.round().to_string();
    let parts = [
        side(at.position.x),
        side(at.position.y),
        side(at.size.x),
        side(at.size.y),
    ];
    parts.join(" ")
}

#[godot_api]
impl INode for ControlsInspector {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.frame == 1 {
            let gradient = GradientTexture2D::new_gd();
            ResourceSaver::singleton().save_ex(&gradient).path("res://face.res").done();
            let held = ClassDb::singleton().instantiate("Settings");
            let Ok(mut shown) = held.try_to::<Gd<Control>>() else {
                say(&["MISSING the class"]);
                return;
            };
            shown.set_size(Vector2::new(800.0, 600.0));
            self.base_mut().add_child(&shown);
            self.shown = Some(shown);
            return;
        }
        let Some(mut shown) = self.shown.clone() else {
            return;
        };
        if self.frame == 4 {
            for name in ["A", "B", "C", "D"] {
                let cell = shown.get_node_as::<Control>(&["Cells/", name].concat());
                say(&["CELL", name, &rect(&cell)]);
            }
            let grid = shown.get_node_as::<GridContainer>("Cells");
            say(&["COLUMNS", &grid.get_columns().to_string()]);
            let scroll = shown.get_node_as::<ScrollContainer>("Scroll");
            say(&[
                "SCROLL",
                &scroll.get_horizontal_scroll_mode().ord().to_string(),
                &scroll.get_vertical_scroll_mode().ord().to_string(),
                &scroll.is_following_focus().to_string(),
                &scroll.get_v_scroll().to_string(),
            ]);
            let mut last = shown.get_node_as::<Control>("Scroll/List/Last");
            last.grab_focus();
            let level = shown.get_node_as::<HSlider>("Level");
            say(&[
                "LEVEL",
                &level.get_value().to_string(),
                &level.get_step().to_string(),
                &level.get_max().to_string(),
            ]);
            let tall = shown.get_node_as::<Range>("Tall");
            say(&["TALL", &tall.get_value().to_string(), &tall.get_step().to_string()]);
            let check = shown.get_node_as::<CheckBox>("Check");
            let switch = shown.get_node_as::<Control>("Switch");
            say(&[
                "CHECK",
                &check.is_toggle_mode().to_string(),
                &check.get_text().to_string(),
                &switch.get_class().to_string(),
            ]);
            let tabs = shown.get_node_as::<TabContainer>("Tabs");
            say(&[
                "TABS",
                &tabs.get_tab_count().to_string(),
                &tabs.get_tab_title(0).to_string(),
                &tabs.get_tab_title(1).to_string(),
            ]);
            let frame = shown.get_node_as::<NinePatchRect>("Frame");
            say(&[
                "FRAME",
                &frame.get_patch_margin(Side::LEFT).to_string(),
                &frame.get_patch_margin(Side::TOP).to_string(),
                &frame.get_patch_margin(Side::BOTTOM).to_string(),
                &frame.get_texture().is_some().to_string(),
            ]);
            let rich = shown.get_node_as::<RichTextLabel>("Rich");
            say(&["RICH", &rich.get_parsed_text().to_string()]);
            let entry = shown.get_node_as::<LineEdit>("Entry");
            say(&["ENTRY", &entry.get_text().to_string(), &entry.get_placeholder().to_string()]);
            let quality = shown.get_node_as::<OptionButton>("Quality");
            say(&[
                "QUALITY",
                &quality.get_item_count().to_string(),
                &quality.get_item_text(1).to_string(),
                &quality.get_selected().to_string(),
            ]);
            let down = |path: &str| shown.get_node_as::<BaseButton>(path).is_pressed().to_string();
            let preset = shown.get_node_as::<OptionButton>("Tabs/Video/Preset");
            let pages = shown.get_node_as::<TabContainer>("Tabs/Video/Pages");
            say(&[
                "START",
                &down("Switch"),
                &down("Tabs/Video/Hold"),
                &preset.get_selected().to_string(),
                &preset.get_text().to_string(),
                &pages.get_current_tab().to_string(),
            ]);
        }
        if self.frame == 8 {
            let scroll = shown.get_node_as::<ScrollContainer>("Scroll");
            say(&["FOLLOWED", &(scroll.get_v_scroll() > 0).to_string()]);
            let mut level = shown.get_node_as::<HSlider>("Level");
            level.set_value(0.8);
            let mut check = shown.get_node_as::<CheckBox>("Check");
            check.set_pressed(true);
            let mut tabs = shown.get_node_as::<TabContainer>("Tabs");
            tabs.set_current_tab(1);
            let mut quality = shown.get_node_as::<OptionButton>("Quality");
            quality.emit_signal("item_selected", &[1.to_variant()]);
            let mut entry = shown.get_node_as::<LineEdit>("Entry");
            entry.emit_signal("text_changed", &["typed".to_variant()]);
            entry.emit_signal("text_submitted", &["sent".to_variant()]);
            let heard = |name: &str| [name, "=", &shown.get(name).to_string()].concat();
            say(&[
                "HEARD",
                &heard("level"),
                &heard("checked"),
                &heard("tab"),
                &heard("item"),
                &heard("changed"),
                &heard("submitted"),
            ]);
            shown.call("Construction", &[]);
            say(&["AGAIN", &shown.get_child_count().to_string()]);
            self.base().get_tree().quit();
        }
    }
}
"#;

fn text(held: &str) -> WidgetProperty {
    WidgetProperty::Text(held.into())
}

fn real(value: f64) -> Made<Float> {
    Ok(Float::new(value).ok_or("not finite")?)
}

fn sized(width: f64, height: f64) -> Made<WidgetProperty> {
    Ok(WidgetProperty::MinimumSize(real(width)?, real(height)?))
}

/// `Settings`, a screen of every new class, whose functions keep what their
/// signals hand them.
fn settings() -> Made<Generated> {
    let engine = catalog::catalog()?;
    let mut desk = Desk::new(0x3da1)?;
    let fixture = &mut desk.fixture;
    let control = taken(fixture, &engine, "Control")?;
    let class = fixture.class("Settings")?;
    fixture.commit(&Refactor::Reparent {
        class,
        base: Some(control),
    })?;
    let number = (DataType::Float, Literal::Float(Float::ZERO));
    let whole = (DataType::Integer, Literal::Integer(-1));
    let words = (DataType::Text, Literal::Text("".into()));
    let flag = (DataType::Boolean, Literal::Boolean(false));
    let kept = [
        ("level", WidgetSignal::ValueChanged, number),
        ("checked", WidgetSignal::Toggled, flag),
        ("tab", WidgetSignal::TabChanged, whole.clone()),
        ("item", WidgetSignal::ItemSelected, whole),
        ("changed", WidgetSignal::TextChanged, words.clone()),
        ("submitted", WidgetSignal::TextSubmitted, words),
    ];
    let mut functions = Vec::new();
    for (name, signal, (ty, value)) in kept {
        let member = exported(fixture, class, name, (ty, value.clone()))?;
        let method = ["keep_", name].concat();
        let body = fixture.method(class, &method, vec![port("held", value)], Vec::new())?;
        let held = fixture.port_of(body.id, true, 0)?;
        keep(fixture, &body, (class, member), (body.entry, held))?;
        functions.push((signal, body.id));
    }
    let handled = |signal| {
        let found = functions.iter().find(|(held, _)| *held == signal);
        let function = found.map(|(_, function)| *function);
        WidgetProperty::Handler(signal, function)
    };

    let (id, root) = widget(fixture)?;
    fixture.commit(&Refactor::Rename {
        id,
        name: "Screen".into(),
    })?;
    let mut placed = |parent: PartId, class, name: &str, properties: Vec<WidgetProperty>| {
        let node = add(fixture, id, parent, class)?;
        named(fixture, id, node, name)?;
        for property in properties {
            set(fixture, id, node, property)?;
        }
        Made::Ok(node)
    };
    let at = |left: f64, top: f64, right: f64, bottom: f64| {
        Made::Ok(WidgetProperty::Offsets(edges([left, top, right, bottom])?))
    };

    let cells = vec![WidgetProperty::Columns(2), at(0.0, 0.0, 300.0, 100.0)?];
    let cells = placed(root, WidgetClass::Grid, "Cells", cells)?;
    for name in ["A", "B", "C", "D"] {
        placed(cells, WidgetClass::Label, name, vec![sized(100.0, 30.0)?])?;
    }
    let scroll = vec![
        WidgetProperty::Bars(ScrollBar::Disabled, ScrollBar::Always),
        WidgetProperty::FollowFocus(true),
        at(0.0, 120.0, 200.0, 180.0)?,
    ];
    let scroll = placed(root, WidgetClass::Scroll, "Scroll", scroll)?;
    let list = placed(scroll, WidgetClass::VBox, "List", Vec::new())?;
    for name in ["First", "Second", "Third", "Last"] {
        placed(list, WidgetClass::Button, name, vec![sized(100.0, 40.0)?])?;
    }
    let level = vec![
        WidgetProperty::Values(ValueRange {
            minimum: Float::ZERO,
            maximum: real(1.0)?,
            value: real(0.5)?,
        }),
        WidgetProperty::Step(Some(real(0.1)?)),
        at(0.0, 200.0, 200.0, 220.0)?,
        handled(WidgetSignal::ValueChanged),
    ];
    placed(root, WidgetClass::HSlider, "Level", level)?;
    let tall = ValueRange {
        value: real(30.0)?,
        ..ValueRange::default()
    };
    let tall = vec![
        WidgetProperty::Values(tall),
        at(220.0, 120.0, 240.0, 220.0)?,
    ];
    placed(root, WidgetClass::VSlider, "Tall", tall)?;
    let check = vec![
        text("Vsync"),
        at(0.0, 230.0, 200.0, 260.0)?,
        handled(WidgetSignal::Toggled),
    ];
    placed(root, WidgetClass::CheckBox, "Check", check)?;
    let switch = vec![
        text("Music"),
        at(0.0, 270.0, 200.0, 300.0)?,
        WidgetProperty::Pressed(true),
    ];
    placed(root, WidgetClass::CheckButton, "Switch", switch)?;
    let tabs = vec![
        at(300.0, 0.0, 600.0, 200.0)?,
        handled(WidgetSignal::TabChanged),
    ];
    let tabs = placed(root, WidgetClass::Tab, "Tabs", tabs)?;
    // What starts other than the engine does, out of the way of the rest.
    let video = placed(tabs, WidgetClass::Panel, "Video", Vec::new())?;
    let hold = vec![WidgetProperty::Toggle(true), WidgetProperty::Pressed(true)];
    placed(video, WidgetClass::Button, "Hold", hold)?;
    let preset = vec![
        WidgetProperty::Items(vec!["Far".into(), "Near".into()]),
        WidgetProperty::Selected(1),
    ];
    placed(video, WidgetClass::Option, "Preset", preset)?;
    let pages = placed(video, WidgetClass::Tab, "Pages", Vec::new())?;
    placed(pages, WidgetClass::Panel, "One", Vec::new())?;
    let two = placed(pages, WidgetClass::Panel, "Two", Vec::new())?;
    let title = vec![WidgetProperty::Title("Audio".into())];
    placed(tabs, WidgetClass::Panel, "Sound", title)?;
    let texture = TextureFile {
        uid: "".into(),
        path: "res://face.res".into(),
    };
    let frame = vec![
        WidgetProperty::Texture(Some(texture)),
        WidgetProperty::Margins(Margins {
            left: 3,
            top: 4,
            right: 5,
            bottom: 6,
        }),
        at(300.0, 220.0, 500.0, 320.0)?,
    ];
    placed(root, WidgetClass::NinePatch, "Frame", frame)?;
    let rich = vec![text("[b]Gold[/b] 10"), at(0.0, 320.0, 200.0, 360.0)?];
    placed(root, WidgetClass::RichText, "Rich", rich)?;
    let entry = vec![
        text("abc"),
        WidgetProperty::Placeholder("Name".into()),
        at(0.0, 380.0, 200.0, 420.0)?,
        handled(WidgetSignal::TextChanged),
        handled(WidgetSignal::TextSubmitted),
    ];
    placed(root, WidgetClass::LineEdit, "Entry", entry)?;
    let quality = vec![
        WidgetProperty::Items(vec!["Low".into(), "High".into()]),
        at(0.0, 440.0, 200.0, 480.0)?,
        handled(WidgetSignal::ItemSelected),
    ];
    placed(root, WidgetClass::Option, "Quality", quality)?;
    set(fixture, id, pages, WidgetProperty::CurrentTab(Some(two)))?;

    let input = Input::capture(&desk.fixture.authoring, |_| None)?;
    let mut generated = compile(&input.against(Some(&engine)))?;
    generated.files.push(SourceFile {
        path: String::from("src/controls_inspector.rs"),
        text: String::from(INSPECTOR),
    });
    let lib = generated.files.iter_mut();
    let lib = { lib }.find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    lib.text = lib.text.replace(
        "mod functions;\n",
        "mod functions;\nmod controls_inspector;\n",
    );
    Ok(generated)
}

fn project(made: &Generated) -> Made<PathBuf> {
    let project = repository().join("target/game-project-widget-controls");
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let store = store_of(Profile::Debug)?;
    let built = store.build(made, Profile::Debug, &AtomicBool::new(false))?;
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    std::fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nrun/main_scene=\"res://main.tscn\"\n",
    )?;
    std::fs::write(
        project.join("main.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Main\" type=\"ControlsInspector\"]\n",
    )?;
    Ok(project)
}

#[test]
fn the_later_controls_are_made_as_told_and_their_signals_hand_over_their_values() -> Outcome {
    let made = settings()?;
    let project = project(&made)?;
    let said = ran(&project, &[])?;
    for expected in [
        "CELL A 0 0 100 30",
        "CELL B 104 0 100 30",
        "CELL C 0 34 100 30",
        "CELL D 104 34 100 30",
        "COLUMNS 2",
        "SCROLL 0 2 true 0",
        "LEVEL 0.5 0.1 1",
        "TALL 30 1",
        "CHECK true Vsync CheckButton",
        "START true true 1 Near 1",
        "TABS 2 Video Audio",
        "FRAME 3 4 6 true",
        "RICH Gold 10",
        "ENTRY abc Name",
        "QUALITY 2 High 0",
        "FOLLOWED true",
        "HEARD level=0.8 checked=true tab=1 item=1 changed=typed submitted=sent",
        "AGAIN 11",
    ] {
        assert!(said.contains(expected), "missing `{expected}` in:\n{said}");
    }
    assert!(!said.contains("ERROR"), "{said}");
    assert!(!said.contains("Frameworks fault"), "{said}");

    // The preview of the editor lays out the same controls.
    builder::add_development(&project, &[])?;
    std::fs::write(
        project.join("preview.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Preview\" type=\"FrameworksPreview\"]\n",
    )?;
    let view = ViewSize {
        width: 800,
        height: 600,
    };
    let cancel = AtomicBool::new(false);
    let laid = builder::preview_layout(&launch::godot()?, &project, "Settings", view, &cancel)?;
    for (path, class) in [
        ("Cells", "GridContainer"),
        ("Scroll/List/Last", "Button"),
        ("Level", "HSlider"),
        ("Tall", "VSlider"),
        ("Check", "CheckBox"),
        ("Switch", "CheckButton"),
        ("Tabs/Sound", "Panel"),
        ("Frame", "NinePatchRect"),
        ("Rich", "RichTextLabel"),
        ("Entry", "LineEdit"),
        ("Quality", "OptionButton"),
    ] {
        let found = laid.controls.iter().find(|held| held.path == path);
        assert_eq!(found.map(|held| held.class.as_str()), Some(class), "{path}");
    }
    let at = |path: &str| laid.controls.iter().find(|held| held.path == path);
    let second = at("Cells/B").map(|held| held.rect.x.round());
    assert_eq!(second, Some(104.0));
    // The preview shows the page the tabs start on.
    for (page, shown) in [("One", false), ("Two", true)] {
        let path = ["Tabs/Video/Pages/", page].concat();
        assert_eq!(at(&path).map(|held| held.visible), Some(shown), "{page}");
    }
    assert!(laid.pixels.is_some());
    Ok(())
}
