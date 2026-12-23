//! What a query saw, drawn where it saw it: each candidate with its score, or
//! the test that dropped it, and the ones kept marked. A debug build only.

use godot::classes::base_material_3d::BillboardMode;
use godot::classes::label_3d::DrawFlags;
use godot::classes::{Label, Label3D, Node2D, Node3D, Os};
use godot::obj::Singleton;
use godot::prelude::*;
use states_core::query::Candidate;

const KEPT: Color = Color::from_rgb(0.3, 0.9, 0.4);
const PICKED: Color = Color::from_rgb(1.0, 0.85, 0.2);
const DROPPED: Color = Color::from_rgb(0.95, 0.35, 0.3);

/// One candidate as it is drawn: the name of the test that dropped it, and
/// whether it is one of the places the answer keeps.
pub(crate) struct Mark {
    pub(crate) candidate: Candidate,
    pub(crate) dropped: &'static str,
    pub(crate) picked: bool,
}

pub(crate) fn possible() -> bool {
    Os::singleton().is_debug_build()
}

fn said(mark: &Mark) -> (String, Color) {
    if mark.candidate.dropped.is_some() {
        return (["x ", mark.dropped].concat(), DROPPED);
    }
    let score = (mark.candidate.point.score * 100.0).round() / 100.0;
    let (lead, color) = if mark.picked {
        ("> ", PICKED)
    } else {
        ("", KEPT)
    };
    ([lead, &score.to_string()].concat(), color)
}

/// The marks of an answer as one node holding a label each, in the world's own
/// coordinates since its parent has none.
pub(crate) fn draw(marks: &[Mark], volume: bool) -> Gd<Node> {
    if volume {
        let mut holder = Node3D::new_alloc();
        for mark in marks {
            let [x, y, z] = mark.candidate.point.at;
            let (text, color) = said(mark);
            let mut label = Label3D::new_alloc();
            label.set_text(&text);
            label.set_modulate(color);
            label.set_billboard_mode(BillboardMode::ENABLED);
            label.set_draw_flag(DrawFlags::DISABLE_DEPTH_TEST, true);
            label.set_position(Vector3::new(x as f32, y as f32 + 0.2, z as f32));
            holder.add_child(&label);
        }
        holder.upcast()
    } else {
        let mut holder = Node2D::new_alloc();
        for mark in marks {
            let [x, y, _] = mark.candidate.point.at;
            let (text, color) = said(mark);
            let mut label = Label::new_alloc();
            label.set_text(&text);
            label.set_modulate(color);
            label.set_position(Vector2::new(x as f32, y as f32));
            holder.add_child(&label);
        }
        holder.upcast()
    }
}
