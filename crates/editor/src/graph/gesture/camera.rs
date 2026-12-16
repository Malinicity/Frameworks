use super::{GraphView, Interaction};
use crate::graph::{CameraAction, frames::frame_bounds, geometry::extent};
use iced::{Point, Rectangle, Vector};

impl Interaction {
    pub fn apply_request(&mut self, view: &GraphView<'_>, bounds: Rectangle) {
        if self.seen == Some(view.camera.sequence) || bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        self.seen = Some(view.camera.sequence);
        self.active = None;
        match view.camera.action {
            CameraAction::FrameAll | CameraAction::FrameSelection => {
                let selected = match view.camera.action {
                    CameraAction::FrameSelection => view.selected,
                    _ => &[],
                };
                let frame_selection = matches!(view.camera.action, CameraAction::FrameSelection);
                let chosen_frame = frame_selection
                    .then_some(view.selected_frame)
                    .flatten()
                    .and_then(|id| view.graph.frame(id));
                let mut rect = chosen_frame
                    .map(|frame| frame_bounds(frame.rect()))
                    .or_else(|| extent(view.graph, selected));
                if rect.is_none()
                    && (!frame_selection || (selected.is_empty() && chosen_frame.is_none()))
                {
                    rect = view
                        .graph
                        .frames()
                        .next()
                        .map(|frame| frame_bounds(frame.rect()));
                }
                if let Some(rect) = rect {
                    let mut x = rect.x - 25.0;
                    let mut y = rect.y - 65.0;
                    let mut right = rect.x + rect.width + 30.0;
                    let mut bottom = rect.y + rect.height + 25.0;
                    if !frame_selection || (selected.is_empty() && chosen_frame.is_none()) {
                        for frame in view.graph.frames() {
                            let bounds = frame_bounds(frame.rect());
                            x = x.min(bounds.x - 14.0);
                            y = y.min(bounds.y - 14.0);
                            right = right.max(bounds.x + bounds.width + 14.0);
                            bottom = bottom.max(bounds.y + bounds.height + 14.0);
                        }
                    }
                    let width = right - x;
                    let height = bottom - y;
                    self.zoom = ((bounds.width - 20.0) / width)
                        .min((bounds.height - 15.0) / height)
                        .clamp(0.25, 1.35);
                    self.offset = Vector::new(
                        (bounds.width - width * self.zoom) * 0.5 - x * self.zoom,
                        (bounds.height - height * self.zoom) * 0.5 - y * self.zoom,
                    );
                }
            }
            action => {
                let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
                let world = self.world(center);
                self.zoom = match action {
                    CameraAction::ZoomIn => self.zoom * 1.15,
                    CameraAction::ZoomOut => self.zoom / 1.15,
                    _ => 1.0,
                }
                .clamp(0.2, 2.5);
                self.offset = Vector::new(
                    center.x - world.x * self.zoom,
                    center.y - world.y * self.zoom,
                );
            }
        }
    }
}
