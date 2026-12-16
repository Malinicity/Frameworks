use super::geometry::{COMMENT_FRAME, Minimap, anchor, bounds as node_bounds, extent, origin};
use super::{CameraAction, GraphView, context};
pub(super) use super::coordinates::{drag_position, marquee};
use crate::studio::{GraphTab, Message};
use iced::advanced::Shell;
use iced::{Event, Point, Rectangle, Vector, keyboard, mouse};
use visual::graph::{Edit, Endpoint, GraphError, NodeId, Position, Revision};

#[derive(Clone, Copy)]
pub enum Gesture {
    Move {
        id: NodeId,
        revision: Revision,
        start: Point,
        origin: Position,
    },
    Marquee {
        start: Point,
        revision: Revision,
        additive: bool,
    },
    Link {
        endpoint: Endpoint,
        output: bool,
        revision: Revision,
    },
    Pan {
        button: mouse::Button,
        start: Point,
        origin: Vector,
    },
}

pub struct Interaction {
    pub zoom: f32,
    pub offset: Vector,
    pub active: Option<Gesture>,
    seen: Option<u64>,
    modifiers: keyboard::Modifiers,
}

impl Default for Interaction {
    fn default() -> Self {
        Self {
            zoom: 0.9,
            offset: Vector::new(24.0, 44.0),
            active: None,
            seen: None,
            modifiers: keyboard::Modifiers::default(),
        }
    }
}

pub(super) fn hit_pin(view: &GraphView<'_>, point: Point, output: bool, radius: f32) -> Option<Endpoint> {
    view.graph.nodes().rev().find_map(|node| {
        let pins = if output {
            node.kind().outputs()
        } else {
            node.kind().inputs()
        };
        pins.iter().enumerate().find_map(|(index, (pin, _))| {
            let endpoint = anchor(node, origin(node), output, index);
            let delta = endpoint - point;
            if delta.x * delta.x + delta.y * delta.y <= radius * radius {
                Some(Endpoint {
                    node: node.id(),
                    pin: *pin,
                })
            } else {
                None
            }
        })
    })
}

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
                if let Some(rect) = extent(view.graph, selected) {
                    let mut x = rect.x - 25.0;
                    let mut y = rect.y - 65.0;
                    let mut right = rect.x + rect.width + 30.0;
                    let mut bottom = rect.y + rect.height + 25.0;
                    if selected.is_empty() && view.tab == GraphTab::Event {
                        x = x.min(COMMENT_FRAME.x - 14.0);
                        y = y.min(COMMENT_FRAME.y - 14.0);
                        right = right.max(COMMENT_FRAME.x + COMMENT_FRAME.width + 14.0);
                        bottom = bottom.max(COMMENT_FRAME.y + COMMENT_FRAME.height + 14.0);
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

    pub fn world(&self, point: Point) -> Point {
        Point::new(
            (point.x - self.offset.x) / self.zoom,
            (point.y - self.offset.y) / self.zoom,
        )
    }

    pub fn update(
        &mut self,
        view: &GraphView<'_>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, Message>,
    ) {
        if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
            self.modifiers = *modifiers;
            return;
        }
        if matches!(
            event,
            Event::Window(iced::window::Event::Unfocused)
                | Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                })
        ) {
            if matches!(event, Event::Window(iced::window::Event::Unfocused)) {
                self.modifiers = keyboard::Modifiers::default();
            }
            if let Some(Gesture::Pan { origin, .. }) = self.active {
                self.offset = origin;
            }
            if view.popup_open {
                shell.publish(Message::DismissPopup);
            }
            if self.active.take().is_some() {
                shell.capture_event();
                shell.request_redraw();
            }
            return;
        }
        let screen = cursor.position_in(bounds);
        let point = screen.map(|point| self.world(point));
        let radius = 10.0 / self.zoom;
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(point) = point else {
                    return;
                };
                if self.active.is_some() {
                    return;
                }
                if view.minimap
                    && let Some(map) = Minimap::new(view.graph, bounds)
                    && let Some(pointer) = cursor.position()
                    && map.rect.contains(pointer)
                {
                    let world = map.point(pointer);
                    self.offset = Vector::new(
                        bounds.width * 0.5 - world.x * self.zoom,
                        bounds.height * 0.5 - world.y * self.zoom,
                    );
                    shell.capture_event();
                    shell.request_redraw();
                    return;
                }
                if let Some((endpoint, output)) = hit_pin(view, point, true, radius).map(|pin| (pin, true)).or_else(|| hit_pin(view, point, false, radius).map(|pin| (pin, false))) {
                    self.active = Some(Gesture::Link {
                        endpoint,
                        output,
                        revision: view.revision,
                    });
                } else {
                    let node = view.graph.nodes().rev().find(|node| {
                        node_bounds(node).contains(point)
                    });
                    let additive = self.modifiers.control() || self.modifiers.shift();
                    if let Some(node) = node {
                        if additive {
                            shell.publish(Message::ToggleSelection(view.tab, view.revision, node.id()));
                        } else {
                            if view.selected.binary_search(&node.id()).is_err() {
                                shell.publish(Message::Select(Some(node.id())));
                            }
                            self.active = Some(Gesture::Move {
                                id: node.id(),
                                revision: view.revision,
                                start: point,
                                origin: node.position(),
                            });
                        }
                    } else {
                        self.active = Some(Gesture::Marquee { start: point, revision: view.revision, additive });
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(button @ (mouse::Button::Middle | mouse::Button::Right))) => {
                if self.active.is_some() {
                    return;
                }
                let Some(start) = screen else {
                    return;
                };
                self.active = Some(Gesture::Pan {
                    button: *button,
                    start,
                    origin: self.offset,
                });
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if self.active.is_some() => {
                if let Some(Gesture::Pan { start, origin, .. }) = self.active
                    && let Some(point) = screen
                {
                    self.offset = origin + (point - start);
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if matches!(self.active, Some(Gesture::Pan { .. })) {
                    return;
                }
                let Some(gesture) = self.active.take() else {
                    return;
                };
                if let Some(point) = point {
                    let command = match gesture {
                        Gesture::Move {
                            id,
                            revision,
                            start,
                            origin,
                        } => {
                            match drag_position(origin, start, point, view.snap) {
                                Ok(position) if position != origin => shell.publish(Message::MoveGroup(view.tab, revision, id, position)),
                                Ok(_) => {}
                                Err(error) => shell.publish(Message::Reject(error)),
                            }
                            None
                        }
                        Gesture::Marquee { start, revision, additive } => {
                            if (point.x - start.x).abs() + (point.y - start.y).abs() > 2.0 {
                                shell.publish(Message::SelectArea(view.tab, revision, marquee(start, point), additive));
                            } else if !additive {
                                shell.publish(Message::Select(None));
                            }
                            None
                        }
                        Gesture::Link { endpoint, output, revision } => {
                            if let Some(other) = hit_pin(view, point, !output, radius) {
                                let (from, to) = if output { (endpoint, other) } else { (other, endpoint) };
                                Some((revision, Edit::Connect(from, to)))
                            } else {
                                if hit_pin(view, point, output, radius).is_some() {
                                    shell.publish(Message::Reject(GraphError::InvalidPin));
                                }
                                None
                            }
                        }
                        Gesture::Pan { .. } => None,
                    };
                    if let Some((revision, edit)) = command {
                        shell.publish(Message::Commit(view.tab, revision, edit));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(button @ (mouse::Button::Middle | mouse::Button::Right))) => {
                let Some(Gesture::Pan { button: started, start, origin }) = self.active else {
                    return;
                };
                if started != *button {
                    return;
                }
                self.active = None;
                if started == mouse::Button::Right
                    && let (Some(pointer), Some(absolute)) = (screen, cursor.position())
                    && (pointer.x - start.x).abs() + (pointer.y - start.y).abs() <= 4.0
                    && (self.offset.x - origin.x).abs() + (self.offset.y - origin.y).abs() <= 4.0
                {
                    self.offset = origin;
                    shell.publish(Message::OpenContext(context::request(
                        view, self.world(pointer), absolute, bounds, radius,
                    )));
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if self.active.is_none() => {
                let (Some(screen), Some(fixed)) = (screen, point) else {
                    return;
                };
                let amount = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 40.0,
                };
                if amount.is_finite() {
                    self.zoom = (self.zoom * 1.15_f32.powf(amount)).clamp(0.2, 2.5);
                    self.offset = Vector::new(
                        screen.x - fixed.x * self.zoom,
                        screen.y - fixed.y * self.zoom,
                    );
                }
            }
            _ => return,
        }
        shell.capture_event();
        shell.request_redraw();
    }
}
