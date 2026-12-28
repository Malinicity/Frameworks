//! Shows what a class makes of itself, in a project of its own. What is shown is a copy made of
//! engine types only: nothing generated or scripted enters the tree. Arguments after `--`: the
//! class, and for a layout the width and height of the window. A layout is not shown: where the
//! engine put each control, what it draws and, when the run is not headless, the pixels of the
//! canvas are written for the builder, and the run ends. With `--dependencies` and names of
//! files, what those files use is written instead.

mod controls;
mod copy;
mod depends;
mod fonts;
mod orbit;
mod paint;
mod pixels;
mod refusal;
mod report;
mod screen;
mod view;

use godot::classes::class_db::ApiType;
use godot::classes::node::ProcessMode;
use godot::classes::{ClassDb, Control, INode, InputEvent, Node, Os, Window};
use godot::prelude::*;
use refusal::Refusal;

/// The frames the containers are given to place what they hold before it is told.
const SETTLE: u8 = 3;
/// The longest side of a view.
const SIDE: u32 = 16_384;
const DEPENDENCIES: &str = "--dependencies";

/// Whether the last call of the engine into the generated code gave up: the library classes
/// (`RefCounted` ones that have `fault_kind`) tell it.
fn last_fault() -> bool {
    let mut db = ClassDb::singleton();
    for name in db.get_inheriters_from_class("RefCounted").as_slice() {
        let name = StringName::from(&name.to_string());
        if db.class_get_api_type(&name) == ApiType::EXTENSION
            && db
                .class_has_method_ex(&name, "fault_kind")
                .no_inheritance(true)
                .done()
            && !db
                .class_call_static(&name, &StringName::from("fault_kind"), &[])
                .stringify()
                .is_empty()
        {
            return true;
        }
    }
    false
}

fn say(line: &str) {
    godot::global::print(&[line.to_variant()]);
}

/// The copy of what an instance of `class` makes, with what it was told to make it. With `left`
/// a node the preview does not copy is left out and named there; without, it is refused.
fn made(class: &str, left: &mut Option<Vec<String>>) -> Result<Gd<Node>, Refusal> {
    let db = ClassDb::singleton();
    let named = StringName::from(class);
    if !db.can_instantiate(&named) {
        return Err(Refusal::NoInstances(class.to_owned()));
    }
    let held = db.instantiate(&named);
    let Ok(mut node) = held.try_to::<Gd<Node>>() else {
        // What counts its references goes with the value; anything else is freed here.
        if !db.is_parent_class(&named, "RefCounted")
            && let Ok(object) = held.try_to::<Gd<Object>>()
        {
            object.free();
        }
        return Err(Refusal::NoConstruction(class.to_owned()));
    };
    if !node.has_method("Construction") {
        node.free();
        return Err(Refusal::NoConstruction(class.to_owned()));
    }
    node.set_process_mode(ProcessMode::DISABLED);
    node.call("Construction", &[]);
    if !node.is_instance_valid() {
        return Err(Refusal::Removed);
    }
    // A fault of the generated code returns as if nothing had happened: the class says the
    // last one of this call.
    let faulted = last_fault();
    if faulted {
        node.free();
        return Err(Refusal::Faulted);
    }
    say(&[
        "Construction of ",
        class,
        " made ",
        &node
            .get_child_count_ex()
            .include_internal(true)
            .done()
            .to_string(),
        " nodes",
    ]
    .concat());
    let shown = copy::display_only(&node, 0, left);
    node.free();
    shown
}

#[derive(GodotClass)]
#[class(init, base=Node)]
struct FrameworksPreview {
    base: Base<Node>,
    /// The window of the view and the copy laid out in it, until it is told.
    laid: Option<(Gd<Window>, Gd<Control>)>,
    frames: u8,
    /// The cameras of the scene that is shown.
    view: Option<view::View>,
}

#[godot_api]
impl INode for FrameworksPreview {
    fn ready(&mut self) {
        let arguments: Vec<String> = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .map(ToString::to_string)
            .collect();
        let done = match arguments.as_slice() {
            [asked, names @ ..] if asked == DEPENDENCIES => {
                let status = match report::write(&depends::answer(names)) {
                    Ok(()) => 0,
                    Err(why) => {
                        godot::global::printerr(&[why.to_variant()]);
                        1
                    }
                };
                self.base().get_tree().quit_ex().exit_code(status).done();
                return;
            }
            [class] => self.show(class),
            [class, width, height] => self.lay_out(class, (width, height)),
            _ => Err(Refusal::Arguments),
        };
        if let Err(why) = done {
            godot::global::printerr(&[why.message().to_variant()]);
            if arguments.len() == 3
                && let Err(unwritten) = report::write(&report::refused(&why))
            {
                godot::global::printerr(&[unwritten.to_variant()]);
            }
            self.base().get_tree().quit_ex().exit_code(1).done();
        }
    }

    fn process(&mut self, _delta: f64) {
        let Some((window, root)) = self.laid.clone() else {
            return;
        };
        self.frames = self.frames.saturating_add(1);
        if self.frames < SETTLE {
            return;
        }
        self.laid = None;
        let told = report::controls(&window, &root).and_then(|mut answer| {
            if let Some(size) = pixels::capture(&window)? {
                answer.set("pixels", &size.to_variant());
            }
            report::write(&answer)
        });
        let status = match told {
            Ok(()) => 0,
            Err(why) => {
                godot::global::printerr(&[why.to_variant()]);
                1
            }
        };
        self.base().get_tree().quit_ex().exit_code(status).done();
    }

    fn input(&mut self, event: Gd<InputEvent>) {
        if let Some(view) = self.view.as_mut() {
            view.input(&event);
        }
    }
}

impl FrameworksPreview {
    /// Make a window of that size and put the copy in it, for the containers to place what they
    /// hold. The canvas it is anchored in is the one the stretch of the project makes of it.
    fn lay_out(&mut self, class: &str, (width, height): (&str, &str)) -> Result<(), Refusal> {
        let side = |held: &str| {
            held.parse::<u32>()
                .ok()
                .filter(|held| (1..=SIDE).contains(held))
        };
        let (Some(width), Some(height)) = (side(width), side(height)) else {
            return Err(Refusal::Arguments);
        };
        let display = match made(class, &mut None)?.try_cast::<Control>() {
            Ok(display) => display,
            Err(other) => {
                other.free();
                return Err(Refusal::NotAControl(class.to_owned()));
            }
        };
        let mut root = self.base().get_tree().get_root();
        let size = Vector2i::new(width as i32, height as i32);
        let mut window = screen::window(&mut root, size);
        self.base_mut().add_child(&window);
        // The stretch of a window inside another reaches the renderer only when its canvas
        // transform is set again.
        window.set_global_canvas_transform(Transform2D::IDENTITY);
        // It holds nothing else, so the control is anchored in its canvas, as one added to a
        // game is.
        window.add_child(&display);
        self.laid = Some((window, display));
        Ok(())
    }

    fn show(&mut self, class: &str) -> Result<(), Refusal> {
        let mut left = Some(Vec::new());
        let display = made(class, &mut left)?;
        let mut root = self.base().get_tree().get_root();
        root.set_title(&["Preview · ", class].concat());
        let mut scene = Node::new_alloc();
        scene.set_process_mode(ProcessMode::DISABLED);
        // The root is still setting up its children, so the scene hangs from this node.
        self.base_mut().add_child(&scene);
        scene.add_child(&display);
        self.view = Some(view::View::of(&mut scene, &display));
        if let Some(left) = left.filter(|left| !left.is_empty()) {
            let line = ["Not shown: ", &left.join(", ")].concat();
            say(&line);
            self.base_mut().add_child(&view::note(&line));
        }
        Ok(())
    }
}
