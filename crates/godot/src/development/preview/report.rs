//! What the builder reads of a layout: each control where the engine put it, or the refusal.
//! It is written to a file of the preview's own project, apart from what the class prints.

use super::refusal::Refusal;
use godot::classes::file_access::ModeFlags;
use godot::classes::{Button, Control, FileAccess, Json, Label, Node, ProgressBar};
use godot::prelude::*;

const ANSWER: &str = "res://frameworks_layout.json";

pub(super) fn refused(why: &Refusal) -> VarDictionary {
    let mut answer = VarDictionary::new();
    answer.set("refusal", &why.word().to_variant());
    answer.set("message", &why.message().to_variant());
    answer
}

/// Every control of the tree of `root`, parents before their children.
pub(super) fn controls(root: &Gd<Control>) -> VarDictionary {
    let mut rows = VarArray::new();
    walk(root, &root.clone().upcast(), &mut rows);
    let mut answer = VarDictionary::new();
    answer.set("controls", &rows.to_variant());
    answer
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

fn walk(root: &Gd<Control>, node: &Gd<Node>, rows: &mut VarArray) {
    if let Ok(control) = node.clone().try_cast::<Control>() {
        let rect = control.get_global_rect();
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
        rows.push(&row.to_variant());
    }
    for child in node.get_children().iter_shared() {
        walk(root, &child, rows);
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
