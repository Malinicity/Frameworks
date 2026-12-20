//! What a drag with the left button amounts to when it is let go.

use super::super::coordinates::{drag_position, marquee};
use super::super::frames::drag_frame;
use super::super::geometry::{NodeHit, hit_node};
use super::{Gesture, Interaction, wires};
use crate::graph::GraphView;
use crate::studio::declare::{Act, Landing};
use crate::studio::{Combine, Message, Place};
use iced::advanced::Shell;
use iced::{Point, Rectangle, mouse};
use visual::graph::Position;

impl Interaction {
    /// Finish the drag in hand, and say whether there was one.
    pub(super) fn release(
        &mut self,
        view: &GraphView<'_>,
        point: Option<Point>,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, Message>,
    ) -> bool {
        if matches!(self.active, Some(Gesture::Pan { .. })) {
            return false;
        }
        let Some(gesture) = self.active.take() else {
            return false;
        };
        // A marquee spans to the canvas edge; other gestures cancel outside it.
        let point = match gesture {
            Gesture::Marquee { .. } => point.or_else(|| {
                let pointer = cursor.position()?;
                Some(self.world(Point::new(
                    (pointer.x - bounds.x).clamp(0.0, bounds.width),
                    (pointer.y - bounds.y).clamp(0.0, bounds.height),
                )))
            }),
            _ => point,
        };
        let Some(point) = point else {
            return true;
        };
        let radius = 10.0 / self.zoom;
        match gesture {
            Gesture::Move {
                id,
                revision,
                start,
                origin,
            } => match drag_position(origin, start, point, view.snap) {
                Ok(position) if position != origin => {
                    shell.publish(Message::MoveGroup(view.tab, revision, id, position));
                }
                Ok(_) => {}
                Err(error) => shell.publish(Message::Reject(error)),
            },
            Gesture::Frame {
                id,
                revision,
                original,
                start,
                mode,
            } => match drag_frame(original, start, point, mode, view.snap) {
                Ok(rect) if rect != original => {
                    shell.publish(Message::FrameCommit(view.tab, revision, id, rect));
                }
                Ok(_) => {}
                Err(error) => shell.publish(Message::Reject(error)),
            },
            Gesture::Marquee {
                start,
                revision,
                combine,
            } => {
                if (point.x - start.x).abs() + (point.y - start.y).abs() > 2.0 {
                    let area = marquee(start, point);
                    shell.publish(Message::SelectArea(view.tab, revision, area, combine));
                } else if combine == Combine::Replace {
                    shell.publish(Message::Select(None));
                }
            }
            Gesture::Link {
                endpoint,
                output,
                revision,
            } => {
                let drop = wires::Drop {
                    endpoint,
                    output,
                    revision,
                    point,
                    radius,
                };
                drop.connect(view, bounds, cursor, shell);
            }
            Gesture::Transfer {
                endpoint,
                output,
                revision,
            } => {
                let drop = wires::Drop {
                    endpoint,
                    output,
                    revision,
                    point,
                    radius,
                };
                drop.transfer(view, shell);
            }
            Gesture::Pan { .. } => {}
        }
        true
    }
}

impl Interaction {
    /// Say where a declaration dragged from a panel was let go, if one was.
    pub(super) fn landed(
        &mut self,
        view: &GraphView<'_>,
        point: Option<Point>,
        screen: Option<Point>,
        shell: &mut Shell<'_, Message>,
    ) -> bool {
        if !view.carried {
            return false;
        }
        let landing = point.zip(screen).map(|(point, screen)| {
            let pin = match hit_node(view.graph, point, 10.0 / self.zoom) {
                Some(NodeHit::Pin(endpoint, output)) => Some((endpoint, output)),
                _ => None,
            };
            Landing {
                tab: view.tab,
                revision: view.revision,
                place: Place {
                    position: Position::new(point.x.round() as i32, point.y.round() as i32),
                    screen,
                },
                pin,
                modifiers: self.modifiers,
            }
        });
        if point.is_some() {
            // What is dropped is edited from the keyboard next. The focus is
            // asked for first, so that it closes nothing the drop offers.
            self.focused = true;
            shell.publish(Message::FocusCanvas);
        }
        shell.publish(Message::Declare(Act::Land(landing)));
        true
    }
}
