//! What a drag would do, drawn while it is held: the outline of the control where it would
//! be, the control that would take it, or why it is refused.

use super::draw;
use super::gesture::Hand;
use super::mapping::Mapping;
use super::picture::{Picture, outline, rect};
use crate::studio::designer::{GRID, Places};
use crate::theme;
use iced::widget::canvas::{self, Frame};
use iced::{Pixels, Point, Rectangle};
use visual::semantic::{Area, PartId, WidgetEdit, WidgetGesture};

const REASON: f32 = 11.0;
/// The side of the outline of a control held over a container.
const HELD: f64 = 40.0;

impl Picture<'_> {
    /// The dragged control as the gesture leaves it, before any layout.
    fn dragged(&self, gesture: WidgetGesture) -> Option<Area> {
        let of = |node: PartId| self.places.areas.get(&node).copied();
        match gesture {
            WidgetGesture::Move { node, by, .. } => {
                let [across, down] = by;
                of(node).map(|held| Area {
                    x: held.x + across,
                    y: held.y + down,
                    ..held
                })
            }
            WidgetGesture::Resize { node, grip, by } => {
                let [across, down] = by;
                of(node).map(|mut held| {
                    if grip.left {
                        held.x += across;
                        held.width -= across;
                    }
                    if grip.right {
                        held.width += across;
                    }
                    if grip.top {
                        held.y += down;
                        held.height -= down;
                    }
                    if grip.bottom {
                        held.height += down;
                    }
                    held.width = held.width.max(0.0);
                    held.height = held.height.max(0.0);
                    held
                })
            }
            WidgetGesture::Add { pointer, .. } => {
                let [x, y] = pointer;
                Some(Area {
                    x,
                    y,
                    width: HELD,
                    height: HELD,
                })
            }
            WidgetGesture::Nudge { .. } => None,
        }
    }

    /// Where `edit` leaves the control, when it is one no container places.
    fn landing(&self, edit: &WidgetEdit) -> Option<Area> {
        let mut next = self.widget.clone();
        let made = next.apply(edit).ok()?;
        let node = made.or(match edit {
            WidgetEdit::Set { node, .. } | WidgetEdit::Place { node, .. } => Some(*node),
            _ => None,
        })?;
        if next.container_of(node).is_some() {
            return None;
        }
        let areas = next.placed(self.widget, &self.places.areas, self.places.canvas);
        areas.get(&node).copied()
    }

    /// The control that would take the dragged one, and the line it would go at.
    fn taker(&self, edit: &WidgetEdit, mapping: Mapping) -> Option<(Rectangle, Option<Rectangle>)> {
        let (node, parent, at) = match edit {
            WidgetEdit::Place {
                node, parent, at, ..
            } => (Some(*node), *parent, *at),
            WidgetEdit::Insert { parent, at, .. } => (None, *parent, *at),
            WidgetEdit::Reorder { node, to } => {
                (Some(*node), self.widget.node(*node)?.parent?, Some(*to))
            }
            _ => return None,
        };
        let room = mapping.panel(rect(*self.places.areas.get(&parent)?));
        let class = self.widget.node(parent)?.class;
        let Some(at) = at.filter(|_| class.is_container()) else {
            return Some((room, None));
        };
        let others = self.widget.children(parent);
        let others = others.filter(|held| Some(held.id) != node);
        let others: Vec<&Area> = others
            .filter_map(|held| self.places.areas.get(&held.id))
            .collect();
        let row = matches!(
            class,
            visual::semantic::WidgetClass::HBox | visual::semantic::WidgetClass::Grid
        );
        let column = class == visual::semantic::WidgetClass::VBox;
        // Before the one now there, or after the last.
        let (held, after) = match others.get(at) {
            Some(held) => (Some(held), false),
            None => (others.last(), true),
        };
        let line = held.filter(|_| row || column).map(|held| {
            let held = mapping.panel(rect(**held));
            if row {
                let x = if after { held.x + held.width } else { held.x };
                Rectangle::new(Point::new(x - 1.0, held.y), [2.0, held.height].into())
            } else {
                let y = if after { held.y + held.height } else { held.y };
                Rectangle::new(Point::new(held.x, y - 1.0), [held.width, 2.0].into())
            }
        });
        Some((room, line))
    }

    pub(super) fn ghost(&self, frame: &mut Frame, hand: &Hand, bounds: Rectangle) {
        // What is let go is refused with its reason: nothing is promised meanwhile.
        if !self.arranges {
            return;
        }
        let gesture = match (hand.drag, hand.at) {
            (Some(drag), Some(at)) if drag.moved => self.gesture(drag, bounds, at),
            (None, Some(at)) => {
                let Some(class) = self.carried.filter(|_| bounds.contains(at)) else {
                    return;
                };
                let local = Point::new(at.x - bounds.x, at.y - bounds.y);
                let pointer = Mapping::new(self.screen, bounds.size()).canvas(local);
                WidgetGesture::Add { class, pointer }
            }
            _ => return,
        };
        let mapping = Mapping::new(self.screen, bounds.size());
        let grid = self.snap.then_some(GRID);
        let Places { areas, canvas, .. } = &self.places;
        let found = self.widget.arrange(areas, *canvas, gesture, grid);
        let colors = theme::colors();
        let edit = found.as_ref().ok().and_then(Option::as_ref);
        let landed = edit.and_then(|edit| self.landing(edit));
        let Some(area) = landed.or_else(|| self.dragged(gesture)) else {
            return;
        };
        let held = mapping.panel(rect(area));
        let color = match &found {
            Ok(Some(_)) => colors.accent,
            Ok(None) => colors.muted,
            Err(_) => colors.red,
        };
        let faint = draw::color([color.r, color.g, color.b, 0.15]);
        frame.fill_rectangle(held.position(), held.size(), faint);
        outline(frame, held, (color, 2.0));
        if let Some((room, line)) = edit.and_then(|edit| self.taker(edit, mapping)) {
            outline(frame, room, (colors.accent, 1.0));
            if let Some(line) = line {
                frame.fill_rectangle(line.position(), line.size(), colors.accent);
            }
        }
        if let Err(why) = found {
            frame.fill_text(canvas::Text {
                content: String::from(why),
                position: Point::new(8.0, bounds.height - 8.0),
                max_width: (bounds.width - 16.0).max(1.0),
                color: colors.red,
                size: Pixels(REASON),
                align_y: iced::alignment::Vertical::Bottom,
                ..Default::default()
            });
        }
    }
}
