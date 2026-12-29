//! The controls that draw with parts of their own: what the preview copies of
//! each, and what has to be given to the copy by its methods.

use super::copy::{BUTTON, CONTROL};
use godot::classes::{Node, OptionButton, TabContainer};
use godot::prelude::*;

/// The limits and the step go before the value they hold.
const SLIDER: [&str; 11] = [
    "min_value",
    "max_value",
    "step",
    "page",
    "exp_edit",
    "rounded",
    "allow_greater",
    "allow_lesser",
    "value",
    "editable",
    "tick_count",
];

/// Controls whose internal children are the engine's own: the copy makes them again.
const COMPOSED: [&str; 5] = [
    "LineEdit",
    "OptionButton",
    "RichTextLabel",
    "ScrollContainer",
    "TabContainer",
];

pub(super) fn properties(kind: &str) -> Option<Vec<&'static str>> {
    let more = |base: &[&'static str], extra: &[&'static str]| [base, extra].concat();
    Some(match kind {
        "GridContainer" => more(&CONTROL, &["columns"]),
        "ScrollContainer" => more(
            &CONTROL,
            &[
                "horizontal_scroll_mode",
                "vertical_scroll_mode",
                "follow_focus",
            ],
        ),
        "HSlider" | "VSlider" => more(&CONTROL, &SLIDER),
        "CheckBox" | "CheckButton" => more(&CONTROL, &BUTTON),
        "TabContainer" => more(&CONTROL, &["tab_alignment", "tabs_visible", "clip_tabs"]),
        "NinePatchRect" => more(
            &CONTROL,
            &[
                "texture",
                "draw_center",
                "patch_margin_left",
                "patch_margin_top",
                "patch_margin_right",
                "patch_margin_bottom",
                "axis_stretch_horizontal",
                "axis_stretch_vertical",
            ],
        ),
        // Whether the text is markup goes before the text.
        "RichTextLabel" => more(
            &CONTROL,
            &[
                "bbcode_enabled",
                "text",
                "fit_content",
                "scroll_active",
                "autowrap_mode",
            ],
        ),
        "LineEdit" => more(
            &CONTROL,
            &[
                "text",
                "placeholder_text",
                "alignment",
                "editable",
                "secret",
            ],
        ),
        // Its words are those of the chosen option, given with the options.
        "OptionButton" => more(&CONTROL, &["flat", "disabled", "alignment", "clip_text"]),
        _ => return None,
    })
}

pub(super) fn composed(copy: &Gd<Node>) -> bool {
    COMPOSED.contains(&copy.get_class().to_string().as_str())
}

/// What a copy is given by its methods, once it holds what the node holds.
pub(super) fn parts(node: &Gd<Node>, copy: &mut Gd<Node>) {
    if let Ok(tabs) = node.clone().try_cast::<TabContainer>()
        && let Ok(mut target) = copy.clone().try_cast::<TabContainer>()
    {
        for index in 0..tabs.get_tab_count() {
            target.set_tab_title(index, &tabs.get_tab_title(index));
        }
        if tabs.get_current_tab() >= 0 {
            target.set_current_tab(tabs.get_current_tab());
        }
    }
    if let Ok(options) = node.clone().try_cast::<OptionButton>()
        && let Ok(mut target) = copy.clone().try_cast::<OptionButton>()
    {
        for index in 0..options.get_item_count() {
            target.add_item(&options.get_item_text(index));
        }
        if options.get_selected() >= 0 {
            target.select(options.get_selected());
        }
    }
}
