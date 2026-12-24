//! What the builder reads of a layout: each control where the engine put it, or the refusal.
//! It is written to a file of the preview's own project, apart from what the class prints.

use super::fonts::Fonts;
use super::refusal::Refusal;
use super::{paint, screen};
use godot::classes::file_access::ModeFlags;
use godot::classes::{Button, Control, FileAccess, Json, Label, Node, ProgressBar, Window};
use godot::prelude::*;

const ANSWER: &str = "res://frameworks_layout.json";

pub(super) fn refused(why: &Refusal) -> VarDictionary {
    let mut answer = VarDictionary::new();
    answer.set("refusal", &why.word().to_variant());
    answer.set("message", &why.message().to_variant());
    answer
}

/// The window `view`, every control of the tree of `root`, parents before their children, and
/// the fonts their texts are drawn with, whose files are written beside the answer.
pub(super) fn controls(view: &Gd<Window>, root: &Gd<Control>) -> Result<VarDictionary, String> {
    let mut rows = VarArray::new();
    let mut fonts = Fonts::default();
    let top = root.clone().upcast();
    walk(root, &top, (Color::WHITE, None), (&mut rows, &mut fonts));
    let mut answer = VarDictionary::new();
    answer.set("screen", &screen::told(view).to_variant());
    answer.set("controls", &rows.to_variant());
    answer.set("fonts", &fonts.write()?.to_variant());
    Ok(answer)
}

/// What the control says: its text, or what a bar writes over itself.
fn text(control: &Gd<Control>) -> String {
    if let Ok(button) = control.clone().try_cast::<Button>() {
        return button.get_text().to_string();
    }
    if let Ok(bar) = control.clone().try_cast::<ProgressBar>() {
        if !bar.is_percentage_shown() {
            return String::new();
        }
        let part = (bar.get_as_ratio() * 100.0).round();
        return [&part.to_string(), "%"].concat();
    }
    match control.clone().try_cast::<Label>() {
        Ok(label) => label.get_text().to_string(),
        Err(_) => String::new(),
    }
}

/// What two rectangles share; empty when nothing.
fn shared(a: Rect2, b: Rect2) -> Rect2 {
    let (ends, other) = (a.position + a.size, b.position + b.size);
    let from = Vector2::new(
        a.position.x.max(b.position.x),
        a.position.y.max(b.position.y),
    );
    let size = Vector2::new(
        (ends.x.min(other.x) - from.x).max(0.0),
        (ends.y.min(other.y) - from.y).max(0.0),
    );
    Rect2::new(from, size)
}

fn walk(
    root: &Gd<Control>,
    node: &Gd<Node>,
    (mut tint, mut clip): (Color, Option<Rect2>),
    (rows, fonts): (&mut VarArray, &mut Fonts),
) {
    if let Ok(control) = node.clone().try_cast::<Control>() {
        let (passed, own) = paint::tints(&control, tint);
        tint = passed;
        let rect = control.get_global_rect();
        // The engine cuts the control itself with what it holds.
        if control.is_clipping_contents() {
            clip = Some(clip.map_or(rect, |above| shared(above, rect)));
        }
        let path = root.get_path_to(&control).to_string();
        let mut row = VarDictionary::new();
        row.set("path", &path.to_variant());
        row.set("class", &control.get_class().to_variant());
        row.set("x", &rect.position.x.to_variant());
        row.set("y", &rect.position.y.to_variant());
        row.set("width", &rect.size.x.to_variant());
        row.set("height", &rect.size.y.to_variant());
        row.set("visible", &control.is_visible_in_tree().to_variant());
        row.set("text", &text(&control).to_variant());
        let painted = paint::of(&control, (own, clip), fonts);
        row.set("paint", &painted.to_variant());
        rows.push(&row.to_variant());
    }
    for child in node.get_children().iter_shared() {
        walk(root, &child, (tint, clip), (rows, fonts));
    }
}

pub(super) fn write(answer: &VarDictionary) -> Result<(), String> {
    let Some(mut file) = FileAccess::open(ANSWER, ModeFlags::WRITE) else {
        return Err(String::from("Preview cannot write its layout"));
    };
    let text = Json::stringify_ex(&answer.to_variant())
        .full_precision(true)
        .done();
    file.store_string(&text);
    Ok(())
}
