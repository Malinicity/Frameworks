//! What a class makes for itself, in a running game: before it is ready, once
//! however often it is done, and never over what others made.

use crate::support::{Fixture, Function, Made, Outcome};
use crate::{TURN, catalog, expect, launch, repository, run, store_of};
use builder::{
    LayoutError, LayoutRefusal, PreviewControl, Profile, ViewSize, install, preview_layout,
};
use compiler::{Input, Origin, SourceFile, compile};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use visual::authoring::Refactor;
use visual::catalog::{Catalog, Form, GLOBAL};
use visual::graph::{
    Builtin, Float, Kind, Literal, NodeId, Parts, Pin, Refer, Service, SymbolId, ValueType,
};
use visual::semantic::{Edges, PartId, SizeFlags, Sizing, WidgetClass, WidgetEdit, WidgetProperty};

const PREVIEW: &str = "[gd_scene format=3]\n\n[node name=\"Preview\" type=\"FrameworksPreview\"]\n";

/// A node that a construction may not have, and whether it works on an object.
type Reaching<'c> = &'c dyn Fn(&mut Maker<'_>) -> Made<(Kind, Option<SymbolId>)>;

struct Maker<'f> {
    fixture: &'f mut Fixture,
    engine: &'f Catalog,
}

impl Maker<'_> {
    fn taken(&mut self, name: &str) -> Made<SymbolId> {
        let offer = self.engine.offer_class(name).ok_or("no class")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    fn method(&mut self, class: &str, name: &str) -> Made<SymbolId> {
        let found = self
            .engine
            .member(class, name, |form| matches!(form, Form::Method { .. }));
        let (owner, member) = found.ok_or("no method")?;
        let offer = self.engine.offer(owner, member).ok_or("no offer")?;
        self.fixture.declare(&Refactor::Take(Box::new(offer)))
    }

    /// The first value a node takes besides the object it works on.
    fn given(&self, body: &Function, node: NodeId) -> Made<Pin> {
        let held = self.fixture.authoring.session(body.graph);
        let node = held.and_then(|held| held.graph().node(node));
        let mut pins = node.ok_or("no node")?.inputs().iter();
        let found =
            pins.find(|spec| matches!(spec.ty, ValueType::Data(_)) && spec.pin != Pin::Target);
        Ok(found.ok_or("it takes nothing")?.pin)
    }

    /// The function that makes the objects of `class`, as the editor adds it.
    fn construction(&mut self, class: SymbolId) -> Made<Function> {
        let made = self.fixture.commit(&Refactor::Construct(class))?;
        let graph = made.graph.ok_or("no graph")?;
        let id = made.symbol.ok_or("no function")?;
        let held = self.fixture.authoring.session(graph).ok_or("no body")?;
        let entry = held.graph().nodes().next().ok_or("no entry")?.id();
        Ok(Function {
            id,
            graph,
            entry,
            ret: None,
        })
    }

    /// Every value a node takes besides the object it works on, in order.
    fn takes(&self, body: &Function, node: NodeId) -> Made<Vec<Pin>> {
        let held = self.fixture.authoring.session(body.graph);
        let node = held.and_then(|held| held.graph().node(node));
        let pins = node.ok_or("no node")?.inputs().iter();
        let found =
            pins.filter(|spec| matches!(spec.ty, ValueType::Data(_)) && spec.pin != Pin::Target);
        Ok(found.map(|spec| spec.pin).collect())
    }

    /// Put `kind` after `last`.
    fn then(&mut self, body: &Function, last: NodeId, kind: Kind) -> Made<NodeId> {
        let node = self.fixture.place_in(body.graph, kind)?;
        self.fixture
            .connect_in(body.graph, (last, Pin::Next), (node, Pin::Enter))?;
        Ok(node)
    }
}

/// Declare `name`, a `base` whose construction gives itself a `child`.
fn bodied(
    make: &mut Maker<'_>,
    add: SymbolId,
    name: &str,
    [base, shape]: [SymbolId; 2],
) -> Made<()> {
    let class = make.fixture.class(name)?;
    make.fixture.commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    let mut body = make.construction(class)?;
    let made = make.then(
        &body,
        body.entry,
        Kind::Service(Service::Create, Some(shape)),
    )?;
    let added = make.then(&body, made, Kind::Call(add))?;
    let this = make
        .fixture
        .place_in(body.graph, Kind::Refer(Refer::Itself(class)))?;
    let call = make.given(&body, added)?;
    make.fixture
        .connect_in(body.graph, (this, Pin::Value), (added, Pin::Target))?;
    make.fixture
        .connect_in(body.graph, (made, Pin::Slot(0)), (added, call))?;
    let ret = make.fixture.returns(&mut body)?;
    make.fixture
        .connect_in(body.graph, (added, Pin::Next), (ret, Pin::Enter))?;
    Ok(())
}

/// Declare `Broken`, a class whose construction divides by zero.
fn broken(make: &mut Maker<'_>, base: SymbolId) -> Made<()> {
    let class = make.fixture.class("Broken")?;
    make.fixture.commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    let none = make.fixture.member(
        class,
        "none",
        visual::graph::DataType::Integer,
        Literal::Integer(0),
    )?;
    let mut body = make.construction(class)?;
    let set = make.then(&body, body.entry, Kind::Set(none))?;
    let get = make.fixture.place_in(body.graph, Kind::Get(none))?;
    let divide = make.fixture.place_in(body.graph, Kind::DivideInteger)?;
    let one = make.fixture.literal_in(body.graph, Literal::Integer(1))?;
    let own = make
        .fixture
        .place_in(body.graph, Kind::Refer(Refer::Itself(class)))?;
    let wires = [
        ((own, Pin::Value), (get, Pin::Target)),
        ((own, Pin::Value), (set, Pin::Target)),
        ((one, Pin::Value), (divide, Pin::Left)),
        ((get, Pin::Value), (divide, Pin::Right)),
        ((divide, Pin::Result), (set, Pin::Value)),
    ];
    for (from, to) in wires {
        make.fixture.connect_in(body.graph, from, to)?;
    }
    let ret = make.fixture.returns(&mut body)?;
    make.fixture
        .connect_in(body.graph, (set, Pin::Next), (ret, Pin::Enter))?;
    Ok(())
}

/// The preview of `class` in `project`: whether it ended well, and what it
/// printed.
fn shown(project: &std::path::Path, class: &str) -> Made<(bool, String, String)> {
    builder::add_development(project, &[])?;
    std::fs::write(project.join("preview.tscn"), PREVIEW)?;
    let shown = std::process::Command::new(launch::godot()?)
        .args(["--headless", "--quit-after", "5", "--path"])
        .arg(project)
        .args(["res://preview.tscn", "--", class])
        .output()?;
    let text = |held: &[u8]| String::from_utf8_lossy(held).into_owned();
    Ok((
        shown.status.success(),
        text(&shown.stdout),
        text(&shown.stderr),
    ))
}

#[test]
fn a_class_makes_itself_before_it_is_ready_and_again_without_leftovers() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0xc05)?;
    let maker = fixture.class("Maker")?;
    let mut make = Maker {
        fixture: &mut fixture,
        engine: &engine,
    };
    let node = make.taken("Node2D")?;
    make.fixture.commit(&Refactor::Reparent {
        class: maker,
        base: Some(node),
    })?;
    let add = make.method("Node", "add_child")?;
    let size = make.fixture.member(
        maker,
        "size",
        visual::graph::DataType::Integer,
        Literal::Integer(0),
    )?;
    let export = Some(Box::new(visual::semantic::Exported::named("size")));
    make.fixture
        .commit(&Refactor::SetExport { id: size, export })?;
    let mut body = make.construction(maker)?;
    let made = make.then(
        &body,
        body.entry,
        Kind::Service(Service::Create, Some(node)),
    )?;
    let added = make.then(&body, made, Kind::Call(add))?;
    let this = make
        .fixture
        .place_in(body.graph, Kind::Refer(Refer::Itself(maker)))?;
    let call = make.given(&body, added)?;
    make.fixture
        .connect_in(body.graph, (this, Pin::Value), (added, Pin::Target))?;
    make.fixture
        .connect_in(body.graph, (made, Pin::Slot(0)), (added, call))?;
    let set = make.then(&body, added, Kind::Set(size))?;
    let get = make.fixture.place_in(body.graph, Kind::Get(size))?;
    let sum = make.fixture.place_in(body.graph, Kind::AddInteger)?;
    let one = make.fixture.literal_in(body.graph, Literal::Integer(1))?;
    let own = make
        .fixture
        .place_in(body.graph, Kind::Refer(Refer::Itself(maker)))?;
    make.fixture
        .connect_in(body.graph, (own, Pin::Value), (get, Pin::Target))?;
    make.fixture
        .connect_in(body.graph, (own, Pin::Value), (set, Pin::Target))?;
    make.fixture
        .connect_in(body.graph, (get, Pin::Value), (sum, Pin::Left))?;
    make.fixture
        .connect_in(body.graph, (one, Pin::Value), (sum, Pin::Right))?;
    make.fixture
        .connect_in(body.graph, (sum, Pin::Result), (set, Pin::Value))?;
    let ret = make.fixture.returns(&mut body)?;
    make.fixture
        .connect_in(body.graph, (set, Pin::Next), (ret, Pin::Enter))?;
    // One whose construction faults: it divides by the member it starts with.
    broken(&mut make, node)?;
    // A physics body with a shape draws nothing, and the preview still has to show it;
    // a timer is a node the preview does not copy.
    let physics = [
        make.taken("CharacterBody3D")?,
        make.taken("CollisionShape3D")?,
    ];
    bodied(&mut make, add, "Body", physics)?;
    let timed = [node, make.taken("Timer")?];
    bodied(&mut make, add, "Quiet", timed)?;
    let heir = make.fixture.class("Heir")?;
    make.fixture.commit(&Refactor::Reparent {
        class: heir,
        base: Some(maker),
    })?;

    let input = Input::capture(&fixture.authoring, |_| None)?;
    let made = compile(&input.against(None))?;
    let project = repository().join("target/game-project-construct");
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    let printed = run(&project, "construct")?;
    let once = "[\"Node:Mine\", \"Node2D:@Node2D@";
    for line in printed.lines() {
        if let Some(said) = line
            .strip_prefix("ONCE ")
            .or_else(|| line.strip_prefix("AGAIN "))
            .or_else(|| line.strip_prefix("READY "))
        {
            assert!(said.starts_with(once), "{printed}");
            assert_eq!(said.matches("Node2D:").count(), 1, "{printed}");
        }
    }
    assert_eq!(printed.matches("READY ").count(), 2, "{printed}");
    // What the editor runs to show it, with the script outside the project.
    let (ended, told, errors) = shown(&project, "Maker")?;
    assert!(ended, "{told}{errors}");
    assert!(
        told.contains("Construction of Maker made 1 nodes"),
        "{told}{errors}"
    );
    assert!(!errors.contains("ERROR"), "{errors}");
    let (ended, told, errors) = shown(&project, "Body")?;
    assert!(ended, "{told}{errors}");
    assert!(
        told.contains("Construction of Body made 1 nodes"),
        "{told}{errors}"
    );
    assert!(told.contains("(CollisionShape3D)"), "{told}{errors}");
    assert!(!errors.contains("ERROR"), "{errors}");
    assert!(!told.contains("Not shown"), "{told}");
    // What the preview does not copy is left out and said, and the rest is shown.
    let (ended, told, errors) = shown(&project, "Quiet")?;
    assert!(ended, "{told}{errors}");
    let left = told.lines().find(|line| line.starts_with("Not shown: "));
    assert_eq!(left, Some("Not shown: Timer"), "{told}{errors}");
    // A construction that faults is not shown as one that made nothing.
    let (ended, told, errors) = shown(&project, "Broken")?;
    assert!(!ended, "{told}{errors}");
    assert!(errors.contains("it faulted"), "{told}{errors}");
    assert!(!told.contains("Construction of Broken made"), "{told}");
    // A layout that cannot be told is refused by its kind.
    for (class, expected) in [
        ("Broken", LayoutRefusal::Faulted),
        ("Maker", LayoutRefusal::NotAControl),
        ("NoSuchClass", LayoutRefusal::NoInstances),
        ("Object", LayoutRefusal::NoConstruction),
    ] {
        match laid(&project, class, (800, 600)) {
            Err(LayoutError::Refused { refusal, .. }) => assert_eq!(refusal, expected, "{class}"),
            other => panic!("{class}: {other:?}"),
        }
    }
    expect(&printed, &["BEFORE [\"Node:Mine\"]", "LEFT 0"]);
    Ok(())
}

/// The layout the preview of `class` tells for a view of `width` by `height`.
fn laid(
    project: &Path,
    class: &str,
    (width, height): (u32, u32),
) -> Result<Vec<PreviewControl>, LayoutError> {
    let engine = launch::godot().map_err(|why| LayoutError::Failed(why.to_string()))?;
    let view = ViewSize { width, height };
    let laid = preview_layout(&engine, project, class, view, &AtomicBool::new(false))?;
    Ok(laid.controls)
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

/// `Card`: one of every control a widget has, under anchors, offsets, size
/// flags and a theme type variation.
fn card(fixture: &mut Fixture) -> Outcome {
    let id = fixture.declare(&Refactor::CreateWidget)?;
    fixture.commit(&Refactor::Rename {
        id,
        name: "Card".into(),
    })?;
    let held = fixture.authoring.symbols().content(id);
    let held = held.and_then(|held| held.widget()).ok_or("no widget")?;
    let root = held.nodes.first().ok_or("no root")?.id;
    let full = WidgetProperty::Anchors(edges([0.0, 0.0, 1.0, 1.0])?);
    let mut add = |parent: PartId, class, name: &str, held: Vec<WidgetProperty>| -> Made<PartId> {
        let edit = WidgetEdit::Add {
            parent,
            at: None,
            class,
        };
        let made = fixture.commit(&Refactor::EditWidget { id, edit })?;
        let node = made.part.ok_or("nothing was added")?;
        let name = name.into();
        let edit = WidgetEdit::Rename { node, name };
        fixture.commit(&Refactor::EditWidget { id, edit })?;
        for property in held {
            let edit = WidgetEdit::Set { node, property };
            fixture.commit(&Refactor::EditWidget { id, edit })?;
        }
        Ok(node)
    };
    let text = |held: &str| WidgetProperty::Text(held.into());
    add(root, WidgetClass::Panel, "Back", vec![full.clone()])?;
    let inset = WidgetProperty::Offsets(edges([10.0, 10.0, -10.0, -10.0])?);
    let pad = add(root, WidgetClass::Margin, "Pad", vec![full.clone(), inset])?;
    let rows = add(pad, WidgetClass::VBox, "Rows", Vec::new())?;
    let large = WidgetProperty::Variation("HeaderLarge".into());
    add(rows, WidgetClass::Label, "Title", vec![text("Menu"), large])?;
    let bar = add(rows, WidgetClass::HBox, "Bar", Vec::new())?;
    let grows = SizeFlags {
        sizing: Sizing::Fill,
        expand: true,
    };
    let wide = WidgetProperty::Horizontal(grows);
    add(bar, WidgetClass::Button, "Play", vec![text("Play"), wide])?;
    add(bar, WidgetClass::Button, "Quit", vec![text("Quit")])?;
    let side = Float::new(32.0).ok_or("not finite")?;
    let small = WidgetProperty::MinimumSize(side, side);
    add(rows, WidgetClass::TextureRect, "Art", vec![small])?;
    let tall = WidgetProperty::Vertical(grows);
    add(rows, WidgetClass::ProgressBar, "Load", vec![tall])?;
    let hidden = WidgetProperty::Visible(false);
    add(
        rows,
        WidgetClass::Button,
        "Secret",
        vec![text("No"), hidden],
    )?;
    let corner = WidgetProperty::Anchors(edges([1.0, 1.0, 1.0, 1.0])?);
    let inside = WidgetProperty::Offsets(edges([-100.0, -30.0, 0.0, 0.0])?);
    add(
        root,
        WidgetClass::Label,
        "Corner",
        vec![corner, inside, text("v1")],
    )?;
    Ok(())
}

/// `Padded`, a class whose own construction overrides a constant of its theme
/// and makes a button: the button ends up where the constant leaves it.
fn padded(fixture: &mut Fixture, engine: &Catalog) -> Outcome {
    let mut make = Maker { fixture, engine };
    let base = make.taken("MarginContainer")?;
    let button = make.taken("Button")?;
    let add = make.method("Node", "add_child")?;
    let constant = make.method("Control", "add_theme_constant_override")?;
    let class = make.fixture.class("Padded")?;
    make.fixture.commit(&Refactor::Reparent {
        class,
        base: Some(base),
    })?;
    let mut body = make.construction(class)?;
    let set = make.then(&body, body.entry, Kind::Call(constant))?;
    let made = make.then(&body, set, Kind::Service(Service::Create, Some(button)))?;
    let added = make.then(&body, made, Kind::Call(add))?;
    let this = make
        .fixture
        .place_in(body.graph, Kind::Refer(Refer::Itself(class)))?;
    let [name, value] = make.takes(&body, set)?[..] else {
        return Err("a name and a constant were expected".into());
    };
    let word = Literal::Builtin(Builtin::StringName, Parts::Text("margin_left".into()));
    let word = make.fixture.literal_in(body.graph, word)?;
    let wide = make.fixture.literal_in(body.graph, Literal::Integer(24))?;
    let child = make.given(&body, added)?;
    for (from, to) in [
        ((this, Pin::Value), (set, Pin::Target)),
        ((word, Pin::Value), (set, name)),
        ((wide, Pin::Value), (set, value)),
        ((this, Pin::Value), (added, Pin::Target)),
        ((made, Pin::Slot(0)), (added, child)),
    ] {
        make.fixture.connect_in(body.graph, from, to)?;
    }
    let ret = make.fixture.returns(&mut body)?;
    make.fixture
        .connect_in(body.graph, (added, Pin::Next), (ret, Pin::Enter))?;
    Ok(())
}

/// Tells where the controls of the running game end up, at two sizes.
const INSPECTOR: &str = r#"//! Tells where the controls of the generated classes end up.
use godot::classes::{Button, ClassDb, Control, INode, Label, Node, ProgressBar};
use godot::prelude::*;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct LayoutInspector {
    base: Base<Node>,
    frame: i64,
    holders: Vec<(&'static str, Gd<Control>, Gd<Control>)>,
}

fn walk(at: &str, root: &Gd<Control>, node: &Gd<Node>) {
    if let Ok(control) = node.clone().try_cast::<Control>() {
        let held = control.get_global_rect();
        let text = if let Ok(button) = control.clone().try_cast::<Button>() {
            button.get_text()
        } else if let Ok(label) = control.clone().try_cast::<Label>() {
            label.get_text()
        } else if let Ok(bar) = control.clone().try_cast::<ProgressBar>()
            && bar.is_percentage_shown()
        {
            let part = (bar.get_as_ratio() * 100.0).round();
            GString::from(&[&part.to_string(), "%"].concat())
        } else {
            GString::new()
        };
        let line = [
            at.to_string(),
            root.get_path_to(&control).to_string(),
            control.get_class().to_string(),
            held.position.x.to_string(),
            held.position.y.to_string(),
            held.size.x.to_string(),
            held.size.y.to_string(),
            control.is_visible_in_tree().to_string(),
            text.to_string(),
        ]
        .join("|");
        godot::global::print(&[line.to_variant()]);
    }
    for child in node.get_children().iter_shared() {
        walk(at, root, &child);
    }
}

#[godot_api]
impl INode for LayoutInspector {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        if self.frame == 1 {
            for class in ["Card", "Padded"] {
                let held = ClassDb::singleton().instantiate(class);
                let Ok(mut made) = held.try_to::<Gd<Control>>() else {
                    godot::global::print(&[["MISSING ", class].concat().to_variant()]);
                    continue;
                };
                made.call("Construction", &[]);
                let mut holder = Control::new_alloc();
                holder.set_size(Vector2::new(800.0, 600.0));
                self.base_mut().add_child(&holder);
                holder.add_child(&made);
                self.holders.push((class, holder, made));
            }
            return;
        }
        if self.frame != 4 && self.frame != 7 {
            return;
        }
        for (class, holder, made) in &mut self.holders {
            let size = holder.get_size();
            walk(&[*class, &size.x.to_string()].concat(), made, &made.clone().upcast());
            holder.set_size(Vector2::new(400.0, 300.0));
        }
        if self.frame == 7 {
            self.base().get_tree().quit();
        }
    }
}
"#;

/// What the preview tells of `class` is what the running game `said` of it.
fn same(said: &str, class: &str, view: (u32, u32), told: &[PreviewControl]) -> Outcome {
    let at = [class, &view.0.to_string()].concat();
    let lines: Vec<Vec<&str>> = said
        .lines()
        .map(|line| line.split('|').collect::<Vec<_>>())
        .filter(|held| held.first() == Some(&at.as_str()))
        .collect();
    assert!(!lines.is_empty(), "nothing of {at} in:\n{said}");
    assert_eq!(lines.len(), told.len(), "{at}: {told:#?}\n{said}");
    for (line, control) in lines.iter().zip(told) {
        let [_, path, kind, x, y, width, height, visible, text] = line[..] else {
            panic!("not a line: {line:?}");
        };
        // A node nobody named is numbered by the run it is in.
        if !path.starts_with('@') {
            assert_eq!(control.path, path, "{at}");
        }
        // The root of the game is of the generated class, its copy of the engine's.
        if path != "." {
            assert_eq!(control.class, kind, "{at} {path}");
        }
        let rect = control.rect;
        let held = [rect.x, rect.y, rect.width, rect.height];
        for (held, expected) in held.into_iter().zip([x, y, width, height]) {
            let expected: f64 = expected.parse()?;
            assert!(
                (held - expected).abs() < 0.01,
                "{at} {path}: {control:?} {line:?}"
            );
        }
        assert_eq!(control.visible, visible == "true", "{at} {path}");
        assert_eq!(control.text, text, "{at} {path}");
    }
    Ok(())
}

#[test]
fn the_preview_of_a_widget_tells_the_layout_the_game_makes() -> Outcome {
    let engine = catalog::catalog()?;
    let mut fixture = Fixture::new(0xc08)?;
    card(&mut fixture)?;
    padded(&mut fixture, &engine)?;
    let input = Input::capture(&fixture.authoring, |_| None)?;
    let mut made = compile(&input.against(Some(&engine)))?;
    made.files.push(SourceFile {
        path: String::from("src/inspector.rs"),
        text: String::from(INSPECTOR),
    });
    let lib = made.files.iter_mut().find(|file| file.path == "src/lib.rs");
    let lib = lib.ok_or("no lib.rs")?;
    lib.text = lib
        .text
        .replace("mod functions;\n", "mod functions;\nmod inspector;\n");
    let project = repository().join("target/game-project-layout");
    {
        let _turn = TURN.lock().map_err(|_| "the store lock was poisoned")?;
        let store = store_of(Profile::Debug)?;
        let built = store.build(&made, Profile::Debug, &AtomicBool::new(false))?;
        launch::clear(&project)?;
        install(&built.generation, &project)?;
    }
    std::fs::write(
        project.join("project.godot"),
        "config_version=5\n\n[application]\nrun/main_scene=\"res://main.tscn\"\n",
    )?;
    std::fs::write(
        project.join("main.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Main\" type=\"LayoutInspector\"]\n",
    )?;
    let game = std::process::Command::new(launch::godot()?)
        .args(["--headless", "--quit-after", "600", "--path"])
        .arg(&project)
        .output()?;
    let said = String::from_utf8_lossy(&game.stdout).replace("\r\n", "\n");
    let errors = String::from_utf8_lossy(&game.stderr);
    assert!(game.status.success(), "{said}{errors}");
    assert!(!errors.contains("ERROR"), "{errors}");

    builder::add_development(&project, &[])?;
    std::fs::write(project.join("preview.tscn"), PREVIEW)?;
    for class in ["Card", "Padded"] {
        for view in [(800, 600), (400, 300)] {
            same(&said, class, view, &laid(&project, class, view)?)?;
        }
    }
    // The override of the theme reached the copy.
    let padded = laid(&project, "Padded", (800, 600))?;
    let button = padded.iter().find(|held| held.class == "Button");
    assert_eq!(button.map(|held| held.rect.x), Some(24.0), "{padded:#?}");
    let empty = laid(&project, "Card", (0, 300));
    assert!(
        matches!(
            empty,
            Err(LayoutError::Refused {
                refusal: LayoutRefusal::Arguments,
                ..
            })
        ),
        "{empty:?}"
    );
    Ok(())
}

#[test]
fn a_construction_that_reaches_the_game_is_refused_where_it_does() -> Outcome {
    let engine = catalog::catalog()?;
    let refused_on = |base: &str, kind: Reaching<'_>| -> Outcome {
        let mut fixture = Fixture::new(0xc06)?;
        let maker = fixture.class("Maker")?;
        let mut make = Maker {
            fixture: &mut fixture,
            engine: &engine,
        };
        let node = make.taken(base)?;
        make.fixture.commit(&Refactor::Reparent {
            class: maker,
            base: Some(node),
        })?;
        let (kind, target) = kind(&mut make)?;
        let body = make.construction(maker)?;
        let used = make.then(&body, body.entry, kind)?;
        if target.is_some() {
            let this = make
                .fixture
                .place_in(body.graph, Kind::Refer(Refer::Itself(maker)))?;
            make.fixture
                .connect_in(body.graph, (this, Pin::Value), (used, Pin::Target))?;
        }
        let input = Input::capture(&make.fixture.authoring, |_| None)?;
        let Err(told) = compile(&input.against(None)) else {
            return Err("it was accepted".into());
        };
        let refusal = told.all().first().ok_or("nothing was said")?;
        assert_eq!(refusal.reason.id(), "FC0025");
        let expected = Origin::node(make.fixture.authoring.id(), body.graph, used, &[]);
        assert_eq!(refusal.origin, Some(expected));
        Ok(())
    };
    let refused = |kind: Reaching<'_>| refused_on("Node2D", kind);
    refused(&|_| Ok((Kind::Service(Service::Measure, None), None)))?;
    refused(&|make| {
        let curve = make.taken("Curve")?;
        Ok((Kind::Service(Service::Load, Some(curve)), None))
    })?;
    refused(&|make| {
        let free = make.method("Node", "print_tree")?;
        Ok((Kind::Call(free), Some(free)))
    })?;
    // What makes an object from data, and what starts to sound by itself.
    refused(&|make| {
        let read = make.method(GLOBAL, "str_to_var")?;
        Ok((Kind::Call(read), None))
    })?;
    // The generator of random numbers is the whole game's, and a video that
    // plays is seen and heard.
    for name in ["seed", "randomize"] {
        refused(&|make| {
            let shared = make.method(GLOBAL, name)?;
            Ok((Kind::Call(shared), None))
        })?;
    }
    refused_on("VideoStreamPlayer", &|make| {
        let play = make.method("VideoStreamPlayer", "play")?;
        Ok((Kind::Call(play), Some(play)))
    })?;
    refused_on("AudioStreamPlayer", &|make| {
        let play = make.method("AudioStreamPlayer", "play")?;
        Ok((Kind::Call(play), Some(play)))
    })
}
