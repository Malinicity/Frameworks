//! The edge around the node that is selected, and around the one under the
//! pointer.

use super::layers::{Extent, Placed};
use super::{Scene, node_bounds};
use crate::graph::GraphView;
use crate::graph::geometry::{CORNER_RADIUS, SHADOW_BLUR};
use crate::theme;
use iced::advanced::Renderer as _;
use iced::advanced::renderer::Quad;
use iced::{Border, Color, Renderer, Shadow, Vector};
use visual::graph::NodeId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Mark {
    Selected,
    Pointed,
}

/// What marks a node. Being selected says more than being pointed at.
pub(super) fn mark(selected: bool, pointed: bool) -> Option<Mark> {
    if selected {
        Some(Mark::Selected)
    } else {
        pointed.then_some(Mark::Pointed)
    }
}

/// Its edge, and the light that spills out of it.
pub(super) fn look(mark: Mark) -> (Border, Shadow) {
    let colors = theme::colors();
    let edge = |color, width| Border {
        color,
        width,
        radius: CORNER_RADIUS.into(),
    };
    match mark {
        Mark::Selected => (
            edge(colors.accent, 2.0),
            Shadow {
                color: colors.accent.scale_alpha(0.7),
                offset: Vector::ZERO,
                blur_radius: SHADOW_BLUR,
            },
        ),
        Mark::Pointed => (edge(colors.text.scale_alpha(0.45), 1.5), Shadow::default()),
    }
}

impl Scene {
    /// The marks of the nodes of `run`, with their pins again over them.
    pub(super) fn outlines(
        &self,
        view: &GraphView<'_>,
        pointed: Option<NodeId>,
        renderer: &mut Renderer,
        window: Extent,
        run: &[Placed],
    ) {
        if view.selected.is_empty() && pointed.is_none() {
            return;
        }
        for item in run.iter().filter(|item| item.paint.intersects(window)) {
            let selected = self.order.is_selected(item.id, view.selected);
            let under = pointed.is_some_and(|id| self.order.is_selected(item.id, &[id]));
            let Some(mark) = mark(selected, under) else {
                continue;
            };
            let Some(node) = view.graph.node(item.id) else {
                continue;
            };
            let (border, shadow) = look(mark);
            renderer.fill_quad(
                Quad {
                    bounds: node_bounds(node),
                    border,
                    shadow,
                    ..Quad::default()
                },
                Color::TRANSPARENT,
            );
            if let Some(paint) = self.nodes.get(&item.id) {
                paint.draw_pins(renderer, node);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selected_node_glows_and_the_pointed_one_only_lights_its_edge() {
        assert_eq!(mark(true, true), Some(Mark::Selected));
        assert_eq!(mark(true, false), Some(Mark::Selected));
        assert_eq!(mark(false, true), Some(Mark::Pointed));
        assert_eq!(mark(false, false), None);
        let (border, glow) = look(Mark::Selected);
        assert_eq!(border.color, theme::colors().accent);
        assert!(glow.color.a > 0.0 && glow.blur_radius > 0.0);
        assert!(glow.blur_radius <= SHADOW_BLUR);
        let (border, glow) = look(Mark::Pointed);
        assert!(border.width > 0.0);
        assert_ne!(border.color, theme::colors().node_border);
        assert!(border.color.a <= 0.5);
        assert_eq!(glow.color.a, 0.0);
    }
}
