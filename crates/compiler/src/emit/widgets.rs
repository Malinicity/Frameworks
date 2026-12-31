//! The controls a class makes of its widget: one direct call of the engine for
//! each control and for each property that is not the one it starts with.
//!
//! The instance is the root. The tree is made once, before anything else the
//! instance does when it is ready, and by its `Construction`, which is also
//! what the preview of a class calls.

use super::contract::Auxiliary;
use super::imports::Need;
use super::names::Names;
use super::ty;
use super::writer::Writer;
use crate::ir::{Class, Function, Program, Qual, Widget, WidgetCall};
use properties::{edges, properties, side, single};
use std::collections::BTreeSet;
use visual::semantic::{Follow, PartId, TextureFile, ThemeFile, WidgetNode, WidgetSide};

mod animations;
mod properties;
mod settings;

/// The field that says the tree was made.
pub(super) const MADE: &str = "widget_made";

/// The functions the signals of the tree of `class` call, each once, in the
/// order they are first connected.
pub(super) fn connected<'p>(program: &'p Program, class: &Class) -> Vec<&'p Function> {
    let calls = class.widget.iter().flat_map(|widget| &widget.calls);
    let mut seen = BTreeSet::new();
    let first = calls.filter(|call| seen.insert((call.function, call.of)));
    first
        .filter_map(|call| program.function(call.function, call.of))
        .collect()
}

/// The line that makes the tree of `class` under `this`.
pub(super) fn call(names: &Names<'_>, class: &Class) -> String {
    [&names.widget(class.id), "(&this);"].concat()
}

/// Over which point the widget of `class` is drawn, if it follows an actor.
fn follows(class: &Class) -> Option<Follow> {
    class.widget.as_ref()?.nodes.first()?.follow
}

fn follower(names: &Names<'_>, class: &Class) -> String {
    [names.widget(class.id).as_str(), "_follow"].concat()
}

/// The line that puts the widget of `class` where its actor is seen.
pub(super) fn follow_call(names: &Names<'_>, class: &Class) -> Option<String> {
    follows(class).map(|_| [&follower(names, class), "(&this);"].concat())
}

/// The function that draws the widget over the 3D actor it is a child of. What
/// is behind the camera is culled, so that the game's own visibility is kept.
fn follow(w: &mut Writer, names: &Names<'_>, class: &Class, held: Follow) {
    let [x, y, z] = held.offset.map(|part| single(part.get()));
    let [across, down] = held.pivot.map(|part| single(part.get()));
    let head = [
        "fn ",
        &follower(names, class),
        "(this: &Gd<",
        &names.class(class.id),
        ">) {",
    ];
    w.open(&head.concat());
    w.line("let mut this = this.clone().upcast::<godot::classes::Control>();");
    w.line("let actor = this.get_parent();");
    w.line("let actor = actor.and_then(|held| held.try_cast::<godot::classes::Node3D>().ok());");
    w.line("let camera = this.get_viewport().and_then(|held| held.get_camera_3d());");
    w.open("let (Some(actor), Some(camera)) = (actor, camera) else {");
    w.line("return;");
    w.close("};");
    let at = [&x, ", ", &y, ", ", &z].concat();
    let at = [
        "let at = actor.to_global(godot::builtin::Vector3::new(",
        &at,
        "));",
    ];
    w.line(&at.concat());
    w.open("if camera.is_position_behind(at) {");
    w.line("this.set_visibility_layer(0);");
    w.line("return;");
    w.close("}");
    w.open("if this.get_visibility_layer() == 0 {");
    w.line("this.set_visibility_layer(1);");
    w.close("}");
    let pivot = [&across, ", ", &down].concat();
    let pivot = ["let pivot = godot::builtin::Vector2::new(", &pivot, ");"];
    w.line(&pivot.concat());
    w.line("let at = camera.unproject_position(at) - this.get_size() * pivot;");
    w.line("this.set_global_position(at);");
    w.close("}");
    w.line("");
}

/// The `Construction` of a class whose author wrote none.
pub(super) fn construction(w: &mut Writer, names: &Names<'_>, class: &Class) {
    w.block(
        &[
            "#[func(gd_self, rename = ",
            &Auxiliary::Construction.name(),
            ")]",
        ]
        .concat(),
    );
    w.open("fn frameworks_construction(this: Gd<Self>) {");
    w.line(&call(names, class));
    w.close("}");
}

/// A file of the project a control is given.
struct Given<'a> {
    uid: &'a str,
    path: &'a str,
    /// The class of the engine it is loaded as.
    class: &'static str,
    /// The method of the control that takes it.
    set: &'static str,
    /// What it is called when it is not there.
    what: &'static str,
}

impl<'a> From<&'a TextureFile> for Given<'a> {
    fn from(held: &'a TextureFile) -> Self {
        Self {
            uid: &held.uid,
            path: &held.path,
            class: "Texture2D",
            set: "set_texture",
            what: "texture",
        }
    }
}

impl<'a> From<&'a ThemeFile> for Given<'a> {
    fn from(held: &'a ThemeFile) -> Self {
        Self {
            uid: &held.uid,
            path: &held.path,
            class: "Theme",
            set: "set_theme",
            what: "theme",
        }
    }
}

/// Give the control `name` a file: by the identity of the file when the engine
/// knows it, else by its path. A file that is not there is told, and the
/// control goes without it.
fn given(w: &mut Writer, name: &str, held: Given<'_>) {
    let path = ty::quoted(held.path);
    w.open("{");
    w.line("let mut loader = godot::classes::ResourceLoader::singleton();");
    if held.uid.is_empty() {
        w.line(&["let place = ", &path, ";"].concat());
    } else {
        let uid = ty::quoted(held.uid);
        w.line("let uids = godot::classes::ResourceUid::singleton();");
        let known = ["uids.has_id(uids.text_to_id(", &uid, "))"].concat();
        let place = [&known, " { ", &uid, " } else { ", &path, " };"].concat();
        w.line(&["let place = if ", &place].concat());
    }
    let load = [
        "godot::tools::try_load::<godot::classes::",
        held.class,
        ">(place).ok()",
    ]
    .concat();
    w.line("let there = loader.exists(place);");
    w.open(&["match there.then(|| ", &load, ").flatten() {"].concat());
    let found = [
        "Some(", held.what, ") => ", name, ".", held.set, "(&", held.what, "),",
    ];
    w.line(&found.concat());
    let told = ["Frameworks: the project has no ", held.what, " ", held.path].concat();
    let told = ["godot::builtin::Variant::from(", &ty::quoted(&told), ")"].concat();
    w.line(&["None => godot::global::push_warning(&[", &told, "]),"].concat());
    w.close("}");
    w.close("}");
}

fn local(id: PartId) -> String {
    ["c", &id.0.to_string()].concat()
}

/// The path of the class of a control: one of the engine, or of the cores the game links.
fn class_path(node: &WidgetNode) -> String {
    let name = node.class.engine_class();
    if node.class.of_cores() {
        return ["rpg_godot::", name].concat();
    }
    ["godot::classes::", &crate::native::class(name)].concat()
}

fn has_focus(node: &WidgetNode) -> bool {
    WidgetSide::ALL
        .into_iter()
        .any(|side| node.focus.get(side).is_some())
}

/// The root, when something is done with it or to it.
fn root(w: &mut Writer, widget: &Widget, root: &WidgetNode) {
    let under = widget.nodes.iter().any(|node| node.parent == Some(root.id));
    let set = properties(root);
    let file = root.texture.is_some() || root.theme.is_some();
    let changed = under || !set.is_empty() || has_focus(root) || file;
    let heard = widget.calls.iter().any(|call| call.node == root.id);
    let aimed = widget.nodes.iter().any(|node| {
        WidgetSide::ALL
            .into_iter()
            .any(|side| node.focus.get(side) == Some(root.id))
    });
    if !(changed || heard || aimed) {
        return;
    }
    let name = local(root.id);
    let binding = if changed { "let mut " } else { "let " };
    let line = [
        binding,
        &name,
        " = this.clone().upcast::<",
        &class_path(root),
        ">();",
    ];
    w.line(&line.concat());
    for held in set {
        w.line(&[&name, ".", &held].concat());
    }
    files(w, &name, root);
}

/// The files the control `name` is given.
fn files(w: &mut Writer, name: &str, node: &WidgetNode) {
    if let Some(held) = &node.texture {
        given(w, name, held.into());
    }
    if let Some(held) = &node.theme {
        given(w, name, held.into());
    }
}

/// The local `name` as an instance of the widget `class` makes. Its tree is
/// made at once and not only when it is ready, so that a preview, which
/// readies nothing, has it too.
fn instance(w: &mut Writer, names: &Names<'_>, name: &str, class: Qual) {
    let path = ["crate::classes::", &names.class(class)].concat();
    let made = [
        "let made = <",
        &path,
        " as godot::obj::NewAlloc>::new_alloc();",
    ];
    w.line(&made.concat());
    w.line(&[&names.widget(class), "(&made);"].concat());
    let held = " = made.upcast::<godot::classes::Control>();";
    w.line(&["let mut ", name, held].concat());
}

/// The place of `page` among the pages of `tabs`, as the engine counts it.
fn place(widget: &Widget, tabs: PartId, page: PartId) -> Option<String> {
    let nodes = widget.nodes.iter();
    let mut pages = nodes.filter(|held| held.parent == Some(tabs));
    let at = pages.position(|held| held.id == page)?;
    Some(at.to_string())
}

/// The title of a page of tabs, given once the page is in them.
fn title(w: &mut Writer, widget: &Widget, node: &WidgetNode, parent: PartId) {
    if node.settings.title.is_empty() {
        return;
    }
    let Some(at) = place(widget, parent, node.id) else {
        return;
    };
    let words = ty::quoted(&node.settings.title);
    let call = [&local(parent), ".set_tab_title(", &at, ", ", &words, ");"];
    w.line(&call.concat());
}

/// The function that makes the tree of `class` under its instance, once.
pub(super) fn write(w: &mut Writer, (program, names): (&Program, &Names<'_>), class: &Class) {
    let Some(widget) = &class.widget else {
        return;
    };
    let Some((first, rest)) = widget.nodes.split_first() else {
        return;
    };
    w.require(Need::Godot);
    if let Some(held) = follows(class) {
        follow(w, names, class, held);
    }
    let head = [
        "fn ",
        &names.widget(class.id),
        "(this: &Gd<",
        &names.class(class.id),
        ">) {",
    ];
    w.open_at(widget.site, &head.concat());
    let made = ["if std::mem::replace(&mut this.clone().bind_mut().", MADE];
    w.open(&[&made.concat(), ", true) {"].concat());
    w.line("return;");
    w.close("}");
    root(w, widget, first);
    for node in rest {
        let name = local(node.id);
        match widget.instances.get(&node.id) {
            Some(class) => instance(w, names, &name, *class),
            None => {
                let made = [
                    "let mut ",
                    &name,
                    " = ",
                    &class_path(node),
                    "::new_alloc();",
                ];
                w.line(&made.concat());
            }
        }
        let called = ty::quoted(&node.name);
        w.line(&[&name, ".set_name(", &called, ");"].concat());
        for held in properties(node) {
            w.line(&[&name, ".", &held].concat());
        }
        files(w, &name, node);
        if let Some(parent) = node.parent {
            w.line(&[&local(parent), ".add_child(&", &name, ");"].concat());
            title(w, widget, node, parent);
        }
    }
    // A page is shown once it is among the others.
    for node in &widget.nodes {
        let at = node
            .settings
            .tab
            .and_then(|page| place(widget, node.id, page));
        if let Some(at) = at {
            w.line(&[&local(node.id), ".set_current_tab(", &at, ");"].concat());
        }
    }
    // The paths are asked of the tree, once all of it is there.
    for node in &widget.nodes {
        let name = local(node.id);
        for at in WidgetSide::ALL {
            let Some(to) = node.focus.get(at) else {
                continue;
            };
            let path = [name.as_str(), ".get_path_to(&", &local(to), ");"].concat();
            w.line(&["let path = ", &path].concat());
            let set = [&name, ".set_focus_neighbor(", side(at), ", &path);"];
            w.line(&set.concat());
        }
    }
    let called = connected(program, class);
    for held in &widget.calls {
        connect(w, widget, &called, held);
    }
    for held in &widget.animations {
        animations::write(w, &local(first.id), held);
    }
    w.close("}");
    w.line("");
}

fn connect(w: &mut Writer, widget: &Widget, called: &[&Function], held: &WidgetCall) {
    let found = called
        .iter()
        .enumerate()
        .find(|(_, function)| function.id == held.function && function.owner == held.of);
    let Some((at, function)) = found else {
        return;
    };
    w.require(Need::Support);
    let method = Auxiliary::Widget(at, function).name();
    let line = [
        "support::connect(&",
        &local(held.node),
        ", \"",
        held.signal.word(),
        "\", &Callable::from_object_method(this, \"",
        &method,
        "\"), ",
        &widget.site.number().to_string(),
        ");",
    ];
    w.site_line(widget.site, &line.concat());
}
