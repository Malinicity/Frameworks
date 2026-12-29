//! The names a grid asks the engine by, made once with it: a redraw or an event makes none.

use godot::prelude::*;

/// What the data of a drag of an item holds.
const DRAGGED: &str = "frameworks_item";
/// Every grid of a scene, so that all redraw when the item in hand changes.
const GRIDS: &str = "frameworks_item_grids";

/// A color of the theme under the type `ItemGrid`, and the one used without it.
pub(super) struct Themed(pub StringName, pub Color);

fn themed(name: &str, color: Color) -> Themed {
    Themed(StringName::from(name), color)
}

pub(super) struct Colors {
    pub cell: Themed,
    pub item: Themed,
    pub border: Themed,
    pub cursor: Themed,
    pub fits: Themed,
    pub blocked: Themed,
    pub held: Themed,
    pub font: Themed,
}

pub(super) struct Keys {
    pub dragged: Variant,
    pub grids: StringName,
    pub redraw: StringName,
    /// The actions that move the cursor, and by how much.
    pub steps: [(StringName, i16, i16); 4],
    pub accept: StringName,
    pub cancel: StringName,
    pub select: StringName,
    pub focused: StringName,
    pub activated: StringName,
    pub moved: StringName,
    pub refused: StringName,
    pub colors: Colors,
}

impl Keys {
    pub(super) fn new() -> Self {
        let step = |name: &str, across, down| (StringName::from(name), across, down);
        Self {
            dragged: DRAGGED.to_variant(),
            grids: StringName::from(GRIDS),
            redraw: StringName::from("queue_redraw"),
            steps: [
                step("ui_left", -1, 0),
                step("ui_right", 1, 0),
                step("ui_up", 0, -1),
                step("ui_down", 0, 1),
            ],
            accept: StringName::from("ui_accept"),
            cancel: StringName::from("ui_cancel"),
            select: StringName::from("ui_select"),
            focused: StringName::from("item_focused"),
            activated: StringName::from("item_activated"),
            moved: StringName::from("item_moved"),
            refused: StringName::from("move_refused"),
            colors: Colors {
                cell: themed("cell_color", Color::from_rgb(0.11, 0.12, 0.14)),
                item: themed("item_color", Color::from_rgb(0.2, 0.22, 0.27)),
                border: themed("item_border_color", Color::from_rgb(0.34, 0.37, 0.44)),
                cursor: themed("cursor_color", Color::from_rgb(0.45, 0.65, 1.0)),
                fits: themed("fits_color", Color::from_rgba(0.3, 0.8, 0.45, 0.35)),
                blocked: themed("blocked_color", Color::from_rgba(0.9, 0.3, 0.3, 0.35)),
                held: themed("held_color", Color::from_rgba(0.0, 0.0, 0.0, 0.55)),
                font: themed("font_color", Color::from_rgb(0.92, 0.93, 0.95)),
            },
        }
    }
}
