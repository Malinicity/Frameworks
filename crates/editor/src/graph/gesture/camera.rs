use super::{GraphView, Interaction};
use crate::graph::{CameraAction, frames::frame_bounds, geometry::extent};
use crate::studio::GraphTab;
use iced::advanced::widget::operation::Focusable;
use iced::{Point, Rectangle, Vector};

/// Graphs whose view is remembered at once.
const KEPT: usize = 64;

/// The graph in front and the views of the ones that were in front before.
#[derive(Default)]
pub(super) struct Views {
    front: Option<GraphTab>,
    kept: Vec<(GraphTab, f32, Vector)>,
}

impl Focusable for Interaction {
    fn is_focused(&self) -> bool {
        self.focused
    }
    fn focus(&mut self) {
        self.focused = true;
    }
    fn unfocus(&mut self) {
        self.focused = false;
    }
}

impl Interaction {
    /// Put back the view `tab` was left with when it comes to the front, and
    /// say whether there was one.
    fn arrive(&mut self, tab: GraphTab) -> bool {
        let Some(left) = self.views.front.replace(tab) else {
            return false;
        };
        if left == tab {
            return false;
        }
        let kept = &mut self.views.kept;
        kept.retain(|(held, ..)| *held != left);
        if kept.len() == KEPT {
            kept.remove(0);
        }
        kept.push((left, self.zoom, self.offset));
        let Some((_, zoom, offset)) = kept.iter().find(|(held, ..)| *held == tab) else {
            return false;
        };
        (self.zoom, self.offset) = (*zoom, *offset);
        true
    }

    pub fn apply_request(&mut self, view: &GraphView<'_>, bounds: Rectangle) {
        let restored = self.arrive(view.tab);
        if self.seen == Some(view.camera.sequence) || bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }
        self.seen = Some(view.camera.sequence);
        self.active = None;
        // A graph coming forward asks to be fitted; its own view outranks that.
        if restored && matches!(view.camera.action, CameraAction::FrameAll) {
            return;
        }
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
                let world = match action {
                    CameraAction::Center(at) => Point::new(at.x() as f32, at.y() as f32),
                    _ => self.world(center),
                };
                self.zoom = match action {
                    CameraAction::Center(_) => self.zoom,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::CameraRequest;
    use crate::studio::GraphTab;
    use visual::document::GraphId;
    use visual::graph::{Edit, GraphError, Kind, Position, Session};

    fn tab(graph: u32) -> GraphTab {
        GraphTab::default().with_graph(GraphId::new(graph))
    }

    #[test]
    fn a_graph_that_is_shown_again_has_the_view_it_was_left_with() {
        let mut canvas = Interaction::default();
        canvas.arrive(tab(1));
        canvas.zoom = 1.6;
        canvas.offset = Vector::new(-300.0, 120.0);
        canvas.arrive(tab(2));
        canvas.zoom = 0.4;
        canvas.arrive(tab(1));
        assert_eq!(
            (canvas.zoom, canvas.offset),
            (1.6, Vector::new(-300.0, 120.0))
        );
    }

    #[test]
    fn staying_on_a_graph_changes_nothing() {
        let mut canvas = Interaction::default();
        canvas.arrive(tab(1));
        canvas.zoom = 1.6;
        canvas.arrive(tab(1));
        assert_eq!(canvas.zoom, 1.6);
    }

    #[test]
    fn the_fit_requested_for_a_graph_coming_forward_leaves_its_kept_view_alone()
    -> Result<(), GraphError> {
        let mut session = Session::new(8, 16)?;
        session.apply(
            session.revision(),
            Edit::Add(Kind::Health, Position::new(900, 700)),
        )?;
        let zoom = std::cell::Cell::new(100);
        let bounds = Rectangle::new(Point::ORIGIN, iced::Size::new(800.0, 600.0));
        let mut canvas = Interaction::default();
        let show = |canvas: &mut Interaction, graph, sequence, action| {
            let view = GraphView {
                graph: session.graph(),
                tab: tab(graph),
                zoom: &zoom,
                snap: false,
                revision: session.revision(),
                selected: &[],
                selected_frame: None,
                camera: CameraRequest { sequence, action },
                minimap: true,
                popup_open: false,
                pointed: None,
                read_only: false,
                flags: Vec::new(),
                related: None,
                carried: false,
                values: Vec::new(),
                lit: None,
                symbols: None,
                declared: 0,
            };
            canvas.apply_request(&view, bounds);
            (canvas.zoom, canvas.offset)
        };
        let fitted = show(&mut canvas, 1, 1, CameraAction::FrameAll);
        let left = (0.5, Vector::new(-300.0, 120.0));
        (canvas.zoom, canvas.offset) = left;
        // A graph seen for the first time is fitted.
        assert_eq!(show(&mut canvas, 2, 2, CameraAction::FrameAll), fitted);
        assert_eq!(show(&mut canvas, 1, 3, CameraAction::FrameAll), left);
        assert_eq!(show(&mut canvas, 1, 3, CameraAction::FrameAll), left);
        // Asking for the fit while staying on the graph still fits it.
        assert_eq!(show(&mut canvas, 1, 4, CameraAction::FrameAll), fitted);
        Ok(())
    }
}
