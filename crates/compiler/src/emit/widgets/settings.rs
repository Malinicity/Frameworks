//! The calls that give a control what only its class, or a few, say.

use super::{side, single};
use crate::emit::ty;
use visual::semantic::{ClassSettings, ScrollBar, ValueRange, WidgetClass, WidgetNode, WidgetSide};

fn bar(held: ScrollBar) -> String {
    let mode = match held {
        ScrollBar::Disabled => "DISABLED",
        ScrollBar::Auto => "AUTO",
        ScrollBar::Always => "SHOW_ALWAYS",
        ScrollBar::Hidden => "SHOW_NEVER",
    };
    ["godot::classes::scroll_container::ScrollMode::", mode].concat()
}

/// The limits and the step of a slider or a bar go before the value they hold,
/// which the engine rounds to the step when it is given.
pub(super) fn values(node: &WidgetNode, out: &mut Vec<String>) {
    let held = node.values;
    let given = held != ValueRange::default();
    if given {
        out.push(["set_min(", &ty::float(held.minimum.get()), ");"].concat());
        out.push(["set_max(", &ty::float(held.maximum.get()), ");"].concat());
    }
    if let Some(step) = node.settings.step {
        out.push(["set_step(", &ty::float(step.get()), ");"].concat());
    }
    if given {
        out.push(["set_value(", &ty::float(held.value.get()), ");"].concat());
    }
}

/// What the class of `node` is given before its text.
pub(super) fn settings(node: &WidgetNode, out: &mut Vec<String>) {
    let held: &ClassSettings = &node.settings;
    let start = ClassSettings::default();
    if node.class == WidgetClass::RichText {
        out.push(String::from("set_use_bbcode(true);"));
    }
    if held.columns != start.columns {
        out.push(["set_columns(", &held.columns.to_string(), ");"].concat());
    }
    let (across, down) = held.bars;
    for (set, mode, at) in [
        ("set_horizontal_scroll_mode(", across, start.bars.0),
        ("set_vertical_scroll_mode(", down, start.bars.1),
    ] {
        if mode != at {
            out.push([set, &bar(mode), ");"].concat());
        }
    }
    if held.follow_focus {
        out.push(String::from("set_follow_focus(true);"));
    }
    for at in WidgetSide::ALL {
        let margin = held.margins.get(at);
        if margin != 0 {
            let margin = margin.to_string();
            let call = ["set_patch_margin(", side(at), ", ", &margin, ");"];
            out.push(call.concat());
        }
    }
    for item in &held.items {
        out.push(["add_item(", &ty::quoted(item), ");"].concat());
    }
    if held.selected != start.selected {
        out.push(["select(", &held.selected.to_string(), ");"].concat());
    }
    if !held.placeholder.is_empty() {
        out.push(["set_placeholder(", &ty::quoted(&held.placeholder), ");"].concat());
    }
    // A method of a class of the cores is reached through its instance.
    if let Some(cell) = held.cell {
        let call = ["bind_mut().set_cell_size(", &cell.to_string(), ");"];
        out.push(call.concat());
    }
}

/// The anchors of a control, all four of a kind: the engine moves an anchor to
/// keep it past its opposite, and the one given after puts that one back. The
/// offsets follow.
pub(super) fn placement(node: &WidgetNode, out: &mut Vec<String>) {
    // Where an instance goes is what holds it that says, and not the root of
    // its own widget, even where that is where a control starts.
    let placed = node.widget.is_some();
    if placed || node.anchors != Default::default() {
        out.extend(super::edges(node.anchors).map(|(at, value)| {
            let call = ["set_anchor_ex(", side(at), ", ", &single(value)];
            [&call.concat(), ").keep_offset(true).done();"].concat()
        }));
    }
    if placed || node.offsets != Default::default() {
        out.extend(
            super::edges(node.offsets)
                .map(|(at, value)| ["set_offset(", side(at), ", ", &single(value), ");"].concat()),
        );
    }
}
