//! Where the controls of a widget are in the last picture: the rectangles the engine gave,
//! moved by what changed in the widget since its build.

use super::{Shown, node_at};
use std::collections::BTreeSet;
use visual::semantic::{Area, Areas, PartId, Widget};

/// The step of the grid of the editor, in canvas units, as the graph snaps to it.
pub(in crate::studio) const GRID: f64 = 20.0;

pub(in crate::studio) struct Places {
    pub areas: Areas,
    /// Those the engine drew nothing of, unless their visibility changed since.
    pub unseen: BTreeSet<PartId>,
    pub canvas: Area,
}

pub(in crate::studio) fn places(shown: &Shown, built: &Widget, now: &Widget) -> Places {
    let [width, height] = shown.screen.canvas;
    let canvas = Area {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    let mut seen = Areas::new();
    let mut unseen = BTreeSet::new();
    for control in &shown.controls {
        let Some(node) = node_at(built, &control.path) else {
            continue;
        };
        let rect = control.rect;
        seen.insert(
            node,
            Area {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            },
        );
        let visible = |widget: &Widget| widget.node(node).map(|held| held.visible);
        if !control.visible && visible(built) == visible(now) {
            unseen.insert(node);
        }
    }
    Places {
        areas: now.placed(built, &seen, canvas),
        unseen,
        canvas,
    }
}
