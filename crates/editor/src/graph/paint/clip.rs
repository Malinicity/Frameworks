//! Cached text holds only the glyphs that were inside the clip when it was
//! prepared, and the renderer prepares it again for a new version or a new
//! transformation but not for a new clip. What the previous clip cut is
//! therefore invalidated when the clip changes.

use super::Scene;
use crate::graph::GraphView;
use crate::graph::frames::frame_bounds;
use crate::graph::geometry::paint_bounds;
use iced::Rectangle;

/// The clip of the last frame, on screen and in graph coordinates.
#[derive(Clone, Copy)]
pub(super) struct Clip {
    screen: Rectangle,
    visible: Rectangle,
}

impl Scene {
    /// Returns how many cached nodes and frames were invalidated.
    pub(super) fn reclip(
        &mut self,
        view: &GraphView<'_>,
        screen: Rectangle,
        visible: Rectangle,
    ) -> usize {
        let Some(previous) = self.clip.replace(Clip { screen, visible }) else {
            return 0;
        };
        if previous.screen == screen {
            return 0;
        }
        let whole = previous.visible;
        let cut = |painted: Rectangle| !painted.is_within(&whole);
        let mut invalidated = 0;
        for (id, paint) in &mut self.nodes {
            if view
                .graph
                .node(*id)
                .is_some_and(|node| cut(paint_bounds(node)))
            {
                paint.clear();
                invalidated += 1;
            }
        }
        for (id, paint) in &self.frames {
            if view
                .graph
                .frame(*id)
                .is_some_and(|frame| cut(frame_bounds(frame.rect())))
            {
                paint.cache.clear();
                invalidated += 1;
            }
        }
        invalidated
    }
}
