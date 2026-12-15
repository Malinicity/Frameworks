use super::GraphView;
use super::paint::{HEIGHT, WIDTH, anchor, origin};
use crate::studio::Message;
use iced::advanced::Shell;
use iced::{Event, Point, Rectangle, Size, Vector, mouse};
use visual::graph::{Edit, Endpoint, Node, NodeId, Position, Revision};

#[derive(Clone, Copy)]
pub enum Gesture {
    Move {
        id: NodeId,
        revision: Revision,
        start: Point,
        origin: Position,
    },
    Link {
        from: Endpoint,
        revision: Revision,
    },
    Pan {
        start: Point,
        origin: Vector,
    },
}

pub struct Interaction {
    pub zoom: f32,
    pub offset: Vector,
    pub active: Option<Gesture>,
}

impl Default for Interaction {
    fn default() -> Self {
        Self {
            zoom: 0.9,
            offset: Vector::new(24.0, 44.0),
            active: None,
        }
    }
}

fn hit_pin(view: &GraphView<'_>, point: Point, output: bool, radius: f32) -> Option<Endpoint> {
    view.graph.nodes().rev().find_map(|node| {
        let pins = if output {
            node.kind().outputs()
        } else {
            node.kind().inputs()
        };
        pins.iter().enumerate().find_map(|(index, (pin, _))| {
            let endpoint = anchor(origin(node), output, index);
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
        if matches!(
            event,
            Event::Window(iced::window::Event::Unfocused)
                | Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                })
        ) {
            if let Some(Gesture::Pan { origin, .. }) = self.active {
                self.offset = origin;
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
                if let Some(from) = hit_pin(view, point, true, radius) {
                    self.active = Some(Gesture::Link {
                        from,
                        revision: view.revision,
                    });
                } else {
                    let node = view.graph.nodes().rev().find(|node| {
                        Rectangle::new(origin(node), Size::new(WIDTH, HEIGHT)).contains(point)
                    });
                    if let Some(node) = node {
                        self.active = Some(Gesture::Move {
                            id: node.id(),
                            revision: view.revision,
                            start: point,
                            origin: node.position(),
                        });
                    }
                    shell.publish(Message::Select(node.map(Node::id)));
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)) => {
                if self.active.is_some() {
                    return;
                }
                let Some(start) = screen else {
                    return;
                };
                self.active = Some(Gesture::Pan {
                    start,
                    origin: self.offset,
                });
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if self.active.is_some() => {
                if let Some(Gesture::Pan { start, origin }) = self.active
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
                            let position = Position::new(
                                (origin.x() as f32 + point.x - start.x).round() as i32,
                                (origin.y() as f32 + point.y - start.y).round() as i32,
                            );
                            (position != origin).then_some((revision, Edit::Move(id, position)))
                        }
                        Gesture::Link { from, revision } => hit_pin(view, point, false, radius)
                            .map(|to| (revision, Edit::Connect(from, to))),
                        Gesture::Pan { .. } => None,
                    };
                    if let Some((revision, edit)) = command {
                        shell.publish(Message::Commit(revision, edit));
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle)) => {
                if !matches!(self.active, Some(Gesture::Pan { .. })) {
                    return;
                }
                self.active = None;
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
                    self.zoom = (self.zoom * 1.12_f32.powf(amount)).clamp(0.25, 2.0);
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
