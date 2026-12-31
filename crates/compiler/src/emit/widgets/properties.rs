//! The calls that give one control what it does not start with.

use super::settings;
use crate::emit::ty;
use visual::semantic::{
    Edges, FocusMode, MouseFilter, SizeFlags, Sizing, WidgetClass, WidgetNode, WidgetSide,
};

pub(super) fn single(value: f64) -> String {
    [ty::float(value).as_str(), " as f32"].concat()
}

pub(super) fn side(side: WidgetSide) -> &'static str {
    match side {
        WidgetSide::Left => "godot::builtin::Side::LEFT",
        WidgetSide::Top => "godot::builtin::Side::TOP",
        WidgetSide::Right => "godot::builtin::Side::RIGHT",
        WidgetSide::Bottom => "godot::builtin::Side::BOTTOM",
    }
}

fn flags(held: SizeFlags) -> String {
    const FLAGS: &str = "godot::classes::control::SizeFlags::";
    let sizing = match held.sizing {
        Sizing::ShrinkBegin => "SHRINK_BEGIN",
        Sizing::Fill => "FILL",
        Sizing::ShrinkCenter => "SHRINK_CENTER",
        Sizing::ShrinkEnd => "SHRINK_END",
    };
    let mut out = [FLAGS, sizing].concat();
    if held.expand {
        out.extend([" | ", FLAGS, "EXPAND"]);
    }
    out
}

fn mouse(held: MouseFilter) -> String {
    let filter = match held {
        MouseFilter::Stop => "STOP",
        MouseFilter::Pass => "PASS",
        MouseFilter::Ignore => "IGNORE",
    };
    ["godot::classes::control::MouseFilter::", filter].concat()
}

fn focus_mode(held: FocusMode) -> String {
    let mode = match held {
        FocusMode::Never => "NONE",
        FocusMode::Click => "CLICK",
        FocusMode::All => "ALL",
    };
    ["godot::classes::control::FocusMode::", mode].concat()
}

pub(super) fn edges(held: Edges) -> [(WidgetSide, f64); 4] {
    [
        (WidgetSide::Left, held.left.get()),
        (WidgetSide::Top, held.top.get()),
        (WidgetSide::Right, held.right.get()),
        (WidgetSide::Bottom, held.bottom.get()),
    ]
}

/// The calls that give a control what it does not start with.
pub(super) fn properties(node: &WidgetNode) -> Vec<String> {
    let mut out = Vec::new();
    settings::placement(node, &mut out);
    let minimum = node.minimum;
    if minimum != Default::default() {
        let (width, height) = (minimum.width.get(), minimum.height.get());
        let size = [&single(width), ", ", &single(height)].concat();
        out.push(["set_custom_minimum_size(Vector2::new(", &size, "));"].concat());
    }
    let axes = [("h", node.horizontal), ("v", node.vertical)];
    for (axis, held) in axes {
        if held != SizeFlags::default() {
            out.push(["set_", axis, "_size_flags(", &flags(held), ");"].concat());
        }
    }
    settings::settings(node, &mut out);
    if !node.text.is_empty() {
        out.push(["set_text(", &ty::quoted(&node.text), ");"].concat());
    }
    if let Some(held) = node.text_align {
        // A button calls the alignment of its text its own way.
        let setter = match node.class {
            WidgetClass::Label | WidgetClass::LineEdit | WidgetClass::RichText => {
                "set_horizontal_alignment("
            }
            _ => "set_text_alignment(",
        };
        let side = held.word().to_ascii_uppercase();
        out.push([setter, "godot::global::HorizontalAlignment::", &side, ");"].concat());
    }
    if let Some(held) = node.text_valign {
        let side = held.word().to_ascii_uppercase();
        let value = ["godot::global::VerticalAlignment::", &side].concat();
        out.push(["set_vertical_alignment(", &value, ");"].concat());
    }
    if !node.visible {
        out.push(String::from("set_visible(false);"));
    }
    if node.toggle {
        out.push(String::from("set_toggle_mode(true);"));
    }
    if node.settings.pressed {
        out.push(String::from("set_pressed_no_signal(true);"));
    }
    if node.clip {
        out.push(String::from("set_clip_contents(true);"));
    }
    if !node.tooltip.is_empty() {
        out.push(["set_tooltip_text(", &ty::quoted(&node.tooltip), ");"].concat());
    }
    if let Some(held) = node.mouse {
        out.push(["set_mouse_filter(", &mouse(held), ");"].concat());
    }
    if let Some(held) = node.focus_mode {
        out.push(["set_focus_mode(", &focus_mode(held), ");"].concat());
    }
    settings::values(node, &mut out);
    if !node.variation.is_empty() {
        let held = ty::quoted(&node.variation);
        out.push(["set_theme_type_variation(", &held, ");"].concat());
    }
    out
}
