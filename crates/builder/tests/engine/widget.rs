//! Widget trees built by their classes in a running game: the controls and where they end up at
//! two sizes, the functions their signals call, a bar that follows a variable, and what the
//! preview of a class shows.

use crate::desk::{Desk, number};
use crate::support::{Fixture, Function, Made, Outcome, port};
use crate::{TURN, catalog, launch, repository, store_of};
use builder::{Profile, ViewSize, install};
use compiler::{Generated, Input, SourceFile, compile};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Refactor, Usage};
use visual::catalog::Catalog;
use visual::graph::{
    Builtin, DataType, Float, Kind, Literal, NodeId, Parts, Pin, Refer, Service, SymbolId,
};
use visual::semantic::{
    Edges, Exported, PartId, SizeFlags, Sizing, TextureFile, ValueRange, WidgetClass, WidgetEdit,
    WidgetProperty, WidgetSide, WidgetSignal,
};

#[path = "widget_controls.rs"]
mod controls;
#[path = "widget_theme.rs"]
mod theme;

#[path = "widget_follow.rs"]
mod follow;

fn taken(fixture: &mut Fixture, engine: &Catalog, name: &str) -> Made<SymbolId> {
    let offer = engine.offer_class(name).ok_or("no class")?;
    fixture.declare(&Refactor::Take(Box::new(offer)))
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

fn named(fixture: &mut Fixture, id: SymbolId, node: PartId, name: &str) -> Outcome {
    let edit = WidgetEdit::Rename {
        node,
        name: name.into(),
    };
    fixture.commit(&Refactor::EditWidget { id, edit })?;
    Ok(())
}

fn set(fixture: &mut Fixture, id: SymbolId, node: PartId, property: WidgetProperty) -> Outcome {
    let edit = WidgetEdit::Set { node, property };
    fixture.commit(&Refactor::EditWidget { id, edit })?;
    Ok(())
}

fn widget(fixture: &mut Fixture) -> Made<(SymbolId, PartId)> {
    let id = fixture.declare(&Refactor::CreateWidget)?;
    let held = fixture.authoring.symbols().content(id);
    let held = held.and_then(|held| held.widget()).ok_or("no widget")?;
    Ok((id, held.nodes.first().ok_or("no root")?.id))
}

fn edges(held: [f64; 4]) -> Made<Edges> {
    let real = |value| Float::new(value).ok_or("not finite");
    let [left, top, right, bottom] = held;
    Ok(Edges {
        left: real(left)?,
        top: real(top)?,
        right: real(right)?,
        bottom: real(bottom)?,
    })
}

/// An exported member of `class` that a handler writes.
fn exported(
    fixture: &mut Fixture,
    class: SymbolId,
    name: &str,
    (ty, value): (DataType, Literal),
) -> Made<SymbolId> {
    let id = fixture.member(class, name, ty, value)?;
    let export = Some(Box::new(Exported::named(name)));
    fixture.commit(&Refactor::SetExport { id, export })?;
    Ok(id)
}

/// Set `member` of the instance to `from`, after the entry of `body`.
fn keep(
    fixture: &mut Fixture,
    body: &Function,
    (class, member): (SymbolId, SymbolId),
    from: (NodeId, Pin),
) -> Outcome {
    let set = fixture.place_in(body.graph, Kind::Set(member))?;
    let own = fixture.place_in(body.graph, Kind::Refer(Refer::Itself(class)))?;
    fixture.connect_in(body.graph, (own, Pin::Value), (set, Pin::Target))?;
    fixture.connect_in(body.graph, from, (set, Pin::Value))?;
    fixture.connect_in(body.graph, (body.entry, Pin::Next), (set, Pin::Enter))
}

/// A method that adds one to `member`.
fn counts(
    fixture: &mut Fixture,
    (class, member): (SymbolId, SymbolId),
    name: &str,
    inputs: Vec<visual::authoring::PortDraft>,
) -> Made<SymbolId> {
    let body = fixture.method(class, name, inputs, Vec::new())?;
    let get = fixture.place_in(body.graph, Kind::Get(member))?;
    let own = fixture.place_in(body.graph, Kind::Refer(Refer::Itself(class)))?;
    let sum = fixture.place_in(body.graph, Kind::AddInteger)?;
    let one = fixture.literal_in(body.graph, Literal::Integer(1))?;
    fixture.connect_in(body.graph, (own, Pin::Value), (get, Pin::Target))?;
    fixture.connect_in(body.graph, (get, Pin::Value), (sum, Pin::Left))?;
    fixture.connect_in(body.graph, (one, Pin::Value), (sum, Pin::Right))?;
    keep(fixture, &body, (class, member), (sum, Pin::Result))?;
    Ok(body.id)
}

/// What `hud` made that a test adds to.
#[derive(Clone, Copy)]
struct Hud {
    class: SymbolId,
    widget: SymbolId,
    root: PartId,
    title: PartId,
}

/// `Hud`, whose functions its widget calls, with a construction of its own.
fn hud(fixture: &mut Fixture, engine: &Catalog) -> Made<Hud> {
    let control = taken(fixture, engine, "Control")?;
    let class = fixture.class("Hud")?;
    fixture.commit(&Refactor::Reparent {
        class,
        base: Some(control),
    })?;
    let whole = (DataType::Integer, Literal::Integer(0));
    let presses = exported(fixture, class, "presses", whole.clone())?;
    let keys = exported(fixture, class, "keys", whole)?;
    let flag = (DataType::Boolean, Literal::Boolean(false));
    let muted = exported(fixture, class, "muted", flag)?;
    let play = counts(fixture, (class, presses), "on_play", Vec::new())?;
    let event = taken(fixture, engine, "InputEvent")?;
    let event = Literal::default_of(DataType::Object(event));
    let input = counts(
        fixture,
        (class, keys),
        "on_input",
        vec![port("event", event)],
    )?;
    let on = vec![port("on", Literal::Boolean(false))];
    let mute = fixture.method(class, "on_mute", on, Vec::new())?;
    let value = fixture.port_of(mute.id, true, 0)?;
    keep(fixture, &mute, (class, muted), (mute.entry, value))?;
    // One that needs no instance, and prints.
    let quitted = fixture.function("quitted", Vec::new(), Vec::new())?;
    let text = fixture.literal_in(quitted.graph, Literal::Text("QUITTED".into()))?;
    let print = fixture.place_in(quitted.graph, Kind::Print)?;
    fixture.connect_in(quitted.graph, (text, Pin::Value), (print, Pin::Message))?;
    fixture.connect_in(
        quitted.graph,
        (quitted.entry, Pin::Next),
        (print, Pin::Enter),
    )?;
    fixture.commit(&Refactor::Construct(class))?;

    let (id, root) = widget(fixture)?;
    let title = add(fixture, id, root, WidgetClass::Label)?;
    let list = add(fixture, id, root, WidgetClass::VBox)?;
    let first = add(fixture, id, list, WidgetClass::Button)?;
    let last = add(fixture, id, list, WidgetClass::Button)?;
    let secret = add(fixture, id, root, WidgetClass::Panel)?;
    for (node, name) in [
        (title, "Title"),
        (list, "List"),
        (first, "Play"),
        (last, "Quit"),
        (secret, "Secret"),
    ] {
        named(fixture, id, node, name)?;
    }
    let grows = SizeFlags {
        sizing: Sizing::Fill,
        expand: true,
    };
    let properties = [
        (root, WidgetProperty::Anchors(edges([0.0, 0.0, 1.0, 1.0])?)),
        (
            title,
            WidgetProperty::Offsets(edges([20.0, 30.0, 220.0, 70.0])?),
        ),
        (title, WidgetProperty::Text("Menu".into())),
        (title, WidgetProperty::Variation("HeaderLarge".into())),
        (list, WidgetProperty::Anchors(edges([0.5, 0.0, 1.0, 1.0])?)),
        (
            list,
            WidgetProperty::Offsets(edges([10.0, 5.0, -10.0, -5.0])?),
        ),
        (first, WidgetProperty::Text("Play".into())),
        (
            first,
            WidgetProperty::MinimumSize(
                Float::new(0.0).ok_or("not finite")?,
                Float::new(40.0).ok_or("not finite")?,
            ),
        ),
        (first, WidgetProperty::Focus(WidgetSide::Bottom, Some(last))),
        (last, WidgetProperty::Vertical(grows)),
        (last, WidgetProperty::Toggle(true)),
        (secret, WidgetProperty::Visible(false)),
        (
            first,
            WidgetProperty::Handler(WidgetSignal::Pressed, Some(play)),
        ),
        (
            last,
            WidgetProperty::Handler(WidgetSignal::Pressed, Some(quitted.id)),
        ),
        (
            last,
            WidgetProperty::Handler(WidgetSignal::Toggled, Some(mute.id)),
        ),
        (
            root,
            WidgetProperty::Handler(WidgetSignal::GuiInput, Some(input)),
        ),
    ];
    for (node, property) in properties {
        set(fixture, id, node, property)?;
    }
    Ok(Hud {
        class,
        widget: id,
        root,
        title,
    })
}

/// A bar of the HUD that follows its health, taken down by a method each time the title hears
/// the pointer, and two textures: one of a file of the project and one of a file not there.
fn health_bar(desk: &mut Desk, hud: Hud) -> Outcome {
    let Hud {
        class,
        widget,
        root,
        title,
    } = hud;
    let health = desk.exported(class, "health", number(100.0)?)?;
    let fixture = &mut desk.fixture;
    let bar = add(fixture, widget, root, WidgetClass::ProgressBar)?;
    named(fixture, widget, bar, "Health")?;
    let values = ValueRange {
        maximum: Float::new(100.0).ok_or("not finite")?,
        value: Float::new(100.0).ok_or("not finite")?,
        ..ValueRange::default()
    };
    set(fixture, widget, bar, WidgetProperty::Values(values))?;
    for (name, path) in [("Face", "res://face.res"), ("Ghost", "res://gone.png")] {
        let shown = add(fixture, widget, root, WidgetClass::TextureRect)?;
        named(fixture, widget, shown, name)?;
        // An identity the engine does not know leaves the path to name the file.
        let uid = if name == "Face" { "uid://unheard" } else { "" };
        let texture = TextureFile {
            uid: uid.into(),
            path: path.into(),
        };
        set(
            fixture,
            widget,
            shown,
            WidgetProperty::Texture(Some(texture)),
        )?;
    }

    let body = fixture.method(class, "on_hit", Vec::new(), Vec::new())?;
    let graph = body.graph;
    let held = desk.put(graph, Kind::Get(health))?;
    let own = desk.this(graph, class)?;
    desk.wire(graph, own, (held, Pin::Target))?;
    let less = desk.put(graph, Kind::Subtract)?;
    desk.wire(graph, (held, Pin::Value), (less, Pin::Left))?;
    let damage = desk.value(graph, number(25.0)?)?;
    desk.wire(graph, damage, (less, Pin::Right))?;
    keep(
        &mut desk.fixture,
        &body,
        (class, health),
        (less, Pin::Result),
    )?;
    let kept = desk.node(graph, |kind| kind == Kind::Set(health))?;
    let of = desk.taken("ProgressBar")?;
    let find = desk.put(graph, Kind::Service(Service::Find, Some(of)))?;
    let place = Literal::Builtin(Builtin::NodePath, Parts::Text("Health".into()));
    desk.fixed(graph, place, find, 0)?;
    let show = desk.uses(graph, ("Range", "set_value"), Usage::Call)?;
    let found = desk.pin(graph, find, true, 0)?;
    desk.wire(graph, found, (show, Pin::Target))?;
    let now = desk.put(graph, Kind::Get(health))?;
    let own = desk.this(graph, class)?;
    desk.wire(graph, own, (now, Pin::Target))?;
    desk.give(graph, (now, Pin::Value), show, 0)?;
    desk.chain(graph, &[kept, find, show])?;
    let heard = WidgetProperty::Handler(WidgetSignal::MouseEntered, Some(body.id));
    set(&mut desk.fixture, widget, title, heard)
}

/// `Card`, a widget that calls nothing, of controls the preview shows.
fn card(fixture: &mut Fixture) -> Outcome {
    let (id, root) = widget(fixture)?;
    fixture.commit(&Refactor::Rename {
        id,
        name: "Card".into(),
    })?;
    let caption = add(fixture, id, root, WidgetClass::Label)?;
    named(fixture, id, caption, "Caption")?;
    set(fixture, id, caption, WidgetProperty::Text("Hello".into()))?;
    let bar = add(fixture, id, root, WidgetClass::ProgressBar)?;
    named(fixture, id, bar, "Charge")?;
    let values = ValueRange {
        value: Float::new(40.0).ok_or("not finite")?,
        ..ValueRange::default()
    };
    set(fixture, id, bar, WidgetProperty::Values(values))
}

/// Looks at the trees the generated classes make, and uses their signals.
const INSPECTOR: &str = r#"//! Looks at the trees of the generated classes and uses their signals.
use godot::classes::{
    ClassDb, Control, GradientTexture2D, INode, InputEventKey, Node, Resource, ResourceSaver,
};
use godot::builtin::Side;
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct WidgetInspector {
    base: Base<Node>,
    frame: i64,
    holder: Option<Gd<Control>>,
}

fn walk(phase: &str, holder: &Gd<Control>, node: &Gd<Node>) {
    for child in node.get_children().iter_shared() {
        if let Ok(control) = child.clone().try_cast::<Control>() {
            let held = control.get_rect();
            let left = ["[", &held.position.x.to_string()].concat();
            let right = [&held.size.y.to_string(), "]"].concat();
            let variation = control.get_theme_type_variation().to_string();
            say(&[
                phase,
                &holder.get_path_to(&control).to_string(),
                &control.get_class().to_string(),
                &left,
                &held.position.y.to_string(),
                &held.size.x.to_string(),
                &right,
                &control.is_visible().to_string(),
                &["'", &variation, "'"].concat(),
            ]);
        }
        walk(phase, holder, &child);
    }
}

/// One line of output, its parts apart by a space.
fn say(parts: &[&str]) {
    godot::global::print(&[parts.join(" ").to_variant()]);
}

/// The class of the texture the control at `path` shows.
fn texture(holder: &Gd<Control>, path: &str) -> String {
    let held = holder.get_node_as::<Node>(path).get("texture");
    match held.try_to::<Gd<Resource>>() {
        Ok(found) => found.get_class().to_string(),
        Err(_) => String::from("none"),
    }
}

fn made(class: &str) -> Option<Gd<Control>> {
    let held = ClassDb::singleton().instantiate(class);
    let mut held = held.try_to::<Gd<Control>>().ok()?;
    held.set_name(class);
    Some(held)
}

#[godot_api]
impl INode for WidgetInspector {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.frame == 1 {
            let mut saver = ResourceSaver::singleton();
            let gradient = GradientTexture2D::new_gd();
            saver.save_ex(&gradient).path("res://face.res").done();
            let (Some(hud), Some(card)) = (made("Hud"), made("Card")) else {
                say(&["MISSING a class"]);
                return;
            };
            let mut holder = Control::new_alloc();
            holder.set_size(Vector2::new(800.0, 600.0));
            self.base_mut().add_child(&holder);
            holder.add_child(&hud);
            holder.add_child(&card);
            self.holder = Some(holder);
            return;
        }
        let Some(mut holder) = self.holder.clone() else {
            return;
        };
        if self.frame == 4 {
            walk("WIDE", &holder, &holder.clone().upcast());
            let play = holder.get_node_as::<Control>("Hud/List/Play");
            let path = play.get_focus_neighbor(Side::BOTTOM);
            say(&["FOCUS", &play.get_node_as::<Node>(&path).get_name().to_string()]);
            holder.set_size(Vector2::new(400.0, 300.0));
        }
        if self.frame == 7 {
            walk("NARROW", &holder, &holder.clone().upcast());
            let mut hud = holder.get_node_as::<Control>("Hud");
            let mut play = holder.get_node_as::<Control>("Hud/List/Play");
            let mut quit = holder.get_node_as::<Control>("Hud/List/Quit");
            play.emit_signal("pressed", &[]);
            play.emit_signal("pressed", &[]);
            quit.emit_signal("pressed", &[]);
            // A button in toggle mode tells of it when the player leaves it down.
            quit.call("set_pressed", &[true.to_variant()]);
            let key = InputEventKey::new_gd();
            hud.emit_signal("gui_input", &[key.to_variant()]);
            let heard = |name: &str| [name, "=", &hud.get(name).to_string()].concat();
            say(&["HEARD", &heard("presses"), &heard("muted"), &heard("keys")]);
            let bar = holder.get_node_as::<Node>("Hud/Health");
            let shows = |name: &str| bar.get(name).to_string();
            say(&["BAR", &shows("value"), "OF", &shows("max_value")]);
            let mut title = holder.get_node_as::<Control>("Hud/Title");
            title.emit_signal("mouse_entered", &[]);
            title.emit_signal("mouse_entered", &[]);
            say(&["HIT", &shows("value"), &hud.get("health").to_string()]);
            let face = texture(&holder, "Hud/Face");
            say(&["SHOWN", &face, &texture(&holder, "Hud/Ghost")]);
            // Made again by name, the tree is not made twice.
            hud.call("Construction", &[]);
            say(&["AGAIN", &hud.get_child_count().to_string()]);
            self.base().get_tree().quit();
        }
    }
}
"#;

fn with_inspector(mut generated: Generated) -> Made<Generated> {
    generated.files.push(SourceFile {
        path: String::from("src/inspector.rs"),
        text: String::from(INSPECTOR),
    });
    let lib = generated.files.iter_mut();
    let lib = { lib }.find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    lib.text = lib
        .text
        .replace("mod functions;\n", "mod functions;\nmod inspector;\n");
    Ok(generated)
}

fn ran(project: &Path, args: &[&str]) -> Made<String> {
    let done = Command::new(launch::godot()?)
        .args(["--headless", "--quit-after", "600", "--path"])
        .arg(project)
        .args(args)
        .output()?;
    let said = [done.stdout, done.stderr].concat();
    let said = String::from_utf8_lossy(&said).replace("\r\n", "\n");
    if !done.status.success() {
        return Err(["the engine failed\n", &said].concat().into());
    }
    Ok(said)
}

fn project(made: &Generated) -> Made<PathBuf> {
    let project = repository().join("target/game-project-widget");
    let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
    let store = store_of(Profile::Debug)?;
    let built = store.build(made, Profile::Debug, &AtomicBool::new(false))?;
    launch::clear(&project)?;
    install(&built.generation, &project)?;
    std::fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nconfig/name=\"widget\"\nrun/main_scene=\"res://main.tscn\"\n",
    )?;
    std::fs::write(
        project.join("main.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Main\" type=\"WidgetInspector\"]\n",
    )?;
    Ok(project)
}

#[test]
fn a_class_builds_the_controls_of_its_widget_and_their_signals_call_its_functions() -> Outcome {
    let engine = catalog::catalog()?;
    let mut desk = Desk::new(0x3d9e)?;
    let held = hud(&mut desk.fixture, &engine)?;
    health_bar(&mut desk, held)?;
    card(&mut desk.fixture)?;
    let input = Input::capture(&desk.fixture.authoring, |_| None)?;
    let made = with_inspector(compile(&input.against(Some(&engine)))?)?;
    let project = project(&made)?;
    let said = ran(&project, &[])?;
    for expected in [
        "WIDE Hud Hud [0 0 800 600] true ''",
        "WIDE Hud/Title Label [20 30 200 40] true 'HeaderLarge'",
        "WIDE Hud/List VBoxContainer [410 5 380 590] true ''",
        "WIDE Hud/List/Play Button [0 0 380 40] true ''",
        "WIDE Hud/List/Quit Button [0 44 380 546] true ''",
        "WIDE Hud/Secret Panel [0 0 0 0] false ''",
        "WIDE Card/Caption Label ",
        "FOCUS Quit",
        "NARROW Hud Hud [0 0 400 300] true ''",
        "NARROW Hud/List VBoxContainer [210 5 180 290] true ''",
        "NARROW Hud/List/Play Button [0 0 180 40] true ''",
        "NARROW Hud/List/Quit Button [0 44 180 246] true ''",
        "QUITTED\n",
        "HEARD presses=2 muted=true keys=1",
        "BAR 100.0 OF 100.0",
        "HIT 50.0 50.0",
        "SHOWN GradientTexture2D none",
        "Frameworks: the project has no texture res://gone.png",
        "AGAIN 6",
    ] {
        assert!(said.contains(expected), "missing `{expected}` in:\n{said}");
    }
    assert!(!said.contains("ERROR"), "{said}");
    assert!(!said.contains("Frameworks fault"), "{said}");
    assert_eq!(said.matches("WIDE Hud/").count(), 8, "{said}");

    // What the editor runs to show a class makes the same controls.
    builder::add_development(&project, &[])?;
    std::fs::write(
        project.join("preview.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Preview\" type=\"FrameworksPreview\"]\n",
    )?;
    let shown = ran(&project, &["res://preview.tscn", "--", "Card"])?;
    assert!(
        shown.contains("Construction of Card made 2 nodes"),
        "{shown}"
    );
    assert!(shown.contains("Caption (Label)"), "{shown}");
    assert!(!shown.contains("ERROR"), "{shown}");
    let view = ViewSize {
        width: 800,
        height: 600,
    };
    let cancel = AtomicBool::new(false);
    let laid = builder::preview_layout(&launch::godot()?, &project, "Card", view, &cancel)?;
    // Without stretch settings the canvas is the window.
    assert_eq!(laid.screen.canvas, [800.0, 600.0]);
    let charge = laid
        .controls
        .iter()
        .find(|control| control.path == "Charge");
    assert_eq!(charge.map(|control| control.text.as_str()), Some("40%"));
    a_preview_apart_from_the_game_takes_its_files(&made, &project)
}

/// The editor shows a construction in a project of its own, which has the files of the game
/// only once they are copied in.
fn a_preview_apart_from_the_game_takes_its_files(made: &Generated, game: &Path) -> Outcome {
    let apart = repository().join("target/preview-of-widget");
    builder::discard(&apart)?;
    builder::sandbox(
        &apart,
        &[
            (
                "project.godot",
                "config_version=5\n\n[application]\nrun/main_scene=\"res://preview.tscn\"\n",
            ),
            (
                "preview.tscn",
                "[gd_scene format=3]\n\n[node name=\"Preview\" type=\"FrameworksPreview\"]\n",
            ),
        ],
    )?;
    builder::add_development(&apart, &[])?;
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(made, Profile::Debug, &AtomicBool::new(false))?;
        builder::install_for_run(&built.generation, &apart, None, &made.contract)?;
    }
    let missing = "Frameworks: the project has no texture res://face.res";
    let without = ran(&apart, &["res://preview.tscn", "--", "Hud"])?;
    assert!(without.contains(missing), "{without}");

    let face = builder::PreviewFile {
        uid: String::new(),
        path: String::from("res://face.res"),
    };
    let cancel = AtomicBool::new(false);
    let engine = launch::godot()?;
    let withheld = builder::preview_assets(&engine, Some(game), &apart, &[face], &cancel)?;
    assert_eq!(withheld, []);
    let shown = ran(&apart, &["res://preview.tscn", "--", "Hud"])?;
    assert!(shown.contains("Construction of Hud made"), "{shown}");
    assert!(!shown.contains(missing), "{shown}");
    Ok(())
}

#[test]
fn a_preview_lays_out_the_widget_another_widget_holds() -> Outcome {
    let mut desk = Desk::new(0x3da0)?;
    let fixture = &mut desk.fixture;
    card(fixture)?;
    let card = fixture.authoring.symbols().contents.last();
    let card = card.ok_or("no card")?.id;
    let (id, root) = widget(fixture)?;
    fixture.commit(&Refactor::Rename {
        id,
        name: "Panelled".into(),
    })?;
    let nest = WidgetEdit::Nest {
        parent: root,
        at: None,
        widget: card,
        name: "Held".into(),
        anchors: Edges::default(),
        offsets: edges([10.0, 20.0, 210.0, 120.0])?,
    };
    fixture.commit(&Refactor::EditWidget { id, edit: nest })?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = compile(&input)?;

    let apart = repository().join("target/preview-of-nested-widget");
    builder::discard(&apart)?;
    builder::sandbox(
        &apart,
        &[
            (
                "project.godot",
                "config_version=5\n\n[application]\nrun/main_scene=\"res://preview.tscn\"\n",
            ),
            (
                "preview.tscn",
                "[gd_scene format=3]\n\n[node name=\"Preview\" type=\"FrameworksPreview\"]\n",
            ),
        ],
    )?;
    builder::add_development(&apart, &[])?;
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
        builder::install_for_run(&built.generation, &apart, None, &made.contract)?;
    }
    let view = ViewSize {
        width: 800,
        height: 600,
    };
    let cancel = AtomicBool::new(false);
    let engine = launch::godot()?;
    let laid = builder::preview_layout(&engine, &apart, "Panelled", view, &cancel)?;
    let at = |path: &str| {
        let found = laid.controls.iter().find(|control| control.path == path);
        found.ok_or_else(|| ["no control at ", path].concat())
    };
    let held = at("Held")?;
    let rect = held.rect;
    let sides = [rect.x, rect.y, rect.width, rect.height].map(f64::round);
    assert_eq!(
        (held.class.as_str(), sides),
        ("Control", [10.0, 20.0, 200.0, 100.0])
    );
    assert_eq!(at("Held/Caption")?.text, "Hello");
    assert_eq!(at("Held/Charge")?.text, "40%");
    Ok(())
}
