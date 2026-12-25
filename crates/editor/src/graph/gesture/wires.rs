//! What the end of a drag from a pin amounts to, and what a double click asks
//! for.

use super::super::context::{hit_wire, kept_over};
use super::super::geometry::{Minimap, NodeHit, hit_node};
use super::super::shapes::{FULL_DETAIL, values};
use super::{GraphView, Interaction};
use crate::graph::Pointed;
use crate::studio::{Asked, Command, Message, Place, Slot, ValueMsg, WireAct};
use iced::advanced::Shell;
use iced::advanced::mouse::{Click, click};
use iced::{Point, Rectangle, Size, mouse};
use visual::graph::{Edit, Endpoint, GraphError, Link, Node, Position, Revision};

/// The most room a list of nodes takes, with its title and search field.
const NODES: Size = Size::new(264.0, 362.0);
/// The room the few conversions between two types take.
const CONVERSIONS: Size = Size::new(264.0, 200.0);

/// A drag that began on a pin, at the moment it is released.
pub(super) struct Drop {
    pub endpoint: Endpoint,
    pub output: bool,
    pub revision: Revision,
    /// Where it was released, on the graph.
    pub point: Point,
    pub radius: f32,
}

impl Drop {
    fn place(&self, bounds: Rectangle, cursor: mouse::Cursor, room: Size) -> Option<Place> {
        Some(Place {
            position: Position::new(self.point.x.round() as i32, self.point.y.round() as i32),
            screen: kept_over(cursor.position()?, bounds, room),
        })
    }

    pub fn connect(
        self,
        view: &GraphView<'_>,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, Message>,
    ) {
        if over_minimap(view, bounds, cursor) {
            return;
        }
        let (tab, revision) = (view.tab, self.revision);
        let message = match hit_node(view.graph, self.point, self.radius) {
            Some(NodeHit::Pin(other, _)) if other == self.endpoint => return,
            Some(NodeHit::Pin(other, direction)) if direction != self.output => {
                let (from, to) = if self.output {
                    (self.endpoint, other)
                } else {
                    (other, self.endpoint)
                };
                match (
                    view.graph.connection_type(from, to),
                    self.place(bounds, cursor, CONVERSIONS),
                ) {
                    (Err(GraphError::NeedsConversion), Some(place)) => {
                        Message::Wire(WireAct::Refused {
                            tab,
                            revision,
                            from,
                            to,
                            place,
                        })
                    }
                    _ => Message::Commit(tab, revision, Edit::Connect(from, to)),
                }
            }
            Some(NodeHit::Pin(..)) => Message::Reject(GraphError::InvalidPin),
            Some(NodeHit::Body(_)) => return,
            None => {
                let Some(place) = self.place(bounds, cursor, NODES) else {
                    return;
                };
                Message::Wire(WireAct::Released {
                    tab,
                    revision,
                    endpoint: self.endpoint,
                    output: self.output,
                    place,
                })
            }
        };
        shell.publish(message);
    }

    pub fn transfer(self, view: &GraphView<'_>, shell: &mut Shell<'_, Message>) {
        match hit_node(view.graph, self.point, self.radius) {
            Some(NodeHit::Pin(other, _)) if other == self.endpoint => {}
            Some(NodeHit::Pin(to, direction)) if direction == self.output => {
                shell.publish(Message::Wire(WireAct::Transfer {
                    tab: view.tab,
                    revision: self.revision,
                    from: self.endpoint,
                    output: self.output,
                    to,
                }));
            }
            Some(NodeHit::Pin(..)) => shell.publish(Message::Reject(GraphError::InvalidPin)),
            _ => {}
        }
    }
}

/// Publish what a second click at `point` asks for. False if nothing there
/// answers to one.
fn double_click(
    view: &GraphView<'_>,
    point: Point,
    screen: Point,
    radius: f32,
    shell: &mut Shell<'_, Message>,
) -> bool {
    match hit_node(view.graph, point, radius) {
        Some(NodeHit::Body(node)) => {
            shell.publish(Message::Select(Some(node.id())));
            shell.publish(Message::Shortcut(Command::Definition));
            true
        }
        Some(NodeHit::Pin(..)) => false,
        None => {
            let Some(link) = hit_wire(view.graph, point, radius) else {
                return false;
            };
            shell.publish(Message::Wire(WireAct::Reroute {
                tab: view.tab,
                revision: view.revision,
                link,
                place: Place {
                    position: Position::new(point.x.round() as i32, point.y.round() as i32),
                    screen,
                },
            }));
            true
        }
    }
}

/// Ask to write the value at `point`, if one is shown there.
pub(super) fn value_at(
    state: &Interaction,
    view: &GraphView<'_>,
    node: &Node,
    point: Point,
    bounds: Rectangle,
    shell: &mut Shell<'_, Message>,
) -> bool {
    let Some((slot, area)) = values::hit(view, node, point) else {
        return false;
    };
    // The value of an input is not drawn from far away, so it is not pressed.
    if matches!(slot, Slot::Input(_)) && state.zoom <= FULL_DETAIL {
        return false;
    }
    let corner = area.position() - Point::ORIGIN;
    let screen = Point::new(bounds.x, bounds.y) + state.offset + corner * state.zoom;
    shell.publish(Message::Given(ValueMsg::Ask(Asked {
        tab: view.tab,
        revision: view.revision,
        slot,
        area: Some(Rectangle::new(screen, area.size() * state.zoom)),
    })));
    shell.capture_event();
    shell.request_redraw();
    true
}

/// Note a press and, if it is the second of a double click that something
/// answers to, publish that answer. True if the press is spent.
pub(super) fn doubled(
    state: &mut Interaction,
    view: &GraphView<'_>,
    point: Point,
    cursor: mouse::Cursor,
    radius: f32,
    shell: &mut Shell<'_, Message>,
) -> bool {
    let Some(screen) = cursor.position() else {
        return false;
    };
    let click = Click::new(screen, mouse::Button::Left, state.click);
    state.click = Some(click);
    let spent = click.kind() == click::Kind::Double
        && state.modifiers.is_empty()
        && double_click(view, point, screen, radius, shell);
    if spent {
        shell.capture_event();
        shell.request_redraw();
    }
    spent
}

/// Keep the wire that is at `point`, and remember it once the pointer is gone.
pub(super) fn point_at(view: &GraphView<'_>, wire: Option<Link>, point: Option<Point>) {
    let Some(held) = view.pointed else {
        return;
    };
    held.set(match wire.zip(point) {
        Some((link, point)) => Some(Pointed {
            tab: view.tab,
            revision: view.revision,
            link,
            position: Position::new(point.x.round() as i32, point.y.round() as i32),
            under: true,
        }),
        None => held.get().map(|held| Pointed {
            under: false,
            ..held
        }),
    });
}

/// The minimap is painted above the graph and owns the pixels it covers.
pub(super) fn over_minimap(view: &GraphView<'_>, bounds: Rectangle, cursor: mouse::Cursor) -> bool {
    view.minimap
        && Minimap::new(view.graph, bounds)
            .zip(cursor.position())
            .is_some_and(|(map, pointer)| map.rect.contains(pointer))
}
