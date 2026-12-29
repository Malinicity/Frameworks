//! The value an unconnected input has, written in the node beside its name,
//! and the value a literal node is.

use super::super::GraphView;
use super::super::geometry::{anchor, size};
use super::{fitted_title, input_type_offset, title_width};
use crate::studio::Slot;
use crate::theme;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::{Point, Rectangle, Size};
use visual::graph::{Endpoint, Given, Literal, Node, Pin, ValueType};
use visual::semantic::Symbols;

pub(super) const SIZE: f32 = 10.0;
const GAP: f32 = 6.0;
const EDGE_INSET: f32 = 10.0;
const HEIGHT: f32 = 17.0;
const INSET: f32 = 5.0;
/// The least and the most a value takes of its row.
const LEAST: f32 = 20.0;
const MOST: f32 = 96.0;

/// The box of the value of input `index`, relative to the corner of the node.
/// An input owns the whole row unless an output shares it; then the box fits
/// between both, or there is none.
pub(in crate::graph) fn place(node: &Node, index: usize) -> Option<Rectangle> {
    let input = node.inputs().get(index)?;
    if !Given::takes(input) {
        return None;
    }
    let width = size(node).width;
    let pin = anchor(node, Point::ORIGIN, false, index);
    let start = input_type_offset(input.label()) + title_width(input.ty.label(), 9.0) + GAP;
    let end = match node.outputs().get(index) {
        None => width - EDGE_INSET,
        Some(output) => {
            let badge = if output.ty == ValueType::Execution {
                0.0
            } else {
                output.ty.label().len() as f32 * 5.4 + 4.0
            };
            width - 13.0 - badge - title_width(output.label(), 11.5) - GAP
        }
    };
    let room = (end - start).min(MOST);
    (room >= LEAST).then(|| {
        let corner = Point::new(start, pin.y - HEIGHT / 2.0);
        Rectangle::new(corner, Size::new(room, HEIGHT))
    })
}

/// The box of the value a literal node is, relative to the corner of the node.
pub(in crate::graph) fn literal_place(node: &Node) -> Option<Rectangle> {
    node.literal()?;
    let pin = anchor(node, Point::ORIGIN, true, 0);
    // What the row keeps for the output of the literal.
    let room = (size(node).width - 112.0).clamp(LEAST, MOST);
    let corner = Point::new(EDGE_INSET, pin.y - HEIGHT / 2.0);
    Some(Rectangle::new(corner, Size::new(room, HEIGHT)))
}

/// A value as it is read in a node.
pub(super) fn text(symbols: Option<&Symbols>, value: &Literal) -> String {
    let brief = value.brief();
    match symbols {
        Some(symbols) if brief.is_empty() && !matches!(value, Literal::Text(_)) => {
            symbols.value_text(value)
        }
        _ => brief,
    }
}

/// What input `pin` of `node` takes while nothing is connected to it.
fn shown(symbols: Option<&Symbols>, node: &Node, pin: Pin) -> String {
    let value = match symbols {
        Some(symbols) => symbols.resting(node, pin),
        None => node.given(pin).cloned(),
    };
    value.map_or(String::from("…"), |value| text(symbols, &value))
}

/// Draw the value of input `index`, whose box starts from `corner`.
pub(super) fn paint(
    frame: &mut Frame,
    symbols: Option<&Symbols>,
    (node, index): (&Node, usize),
    corner: Point,
    opacity: f32,
) {
    let (Some(area), Some(input)) = (place(node, index), node.inputs().get(index)) else {
        return;
    };
    let content = shown(symbols, node, input.pin);
    let written = node.given(input.pin).is_some();
    let area = area + (corner - Point::ORIGIN);
    boxed(frame, area, content, written, opacity);
}

/// Draw the value of a literal node whose corner is `corner`.
pub(super) fn paint_literal(
    frame: &mut Frame,
    symbols: Option<&Symbols>,
    node: &Node,
    corner: Point,
    opacity: f32,
) {
    let (Some(area), Some(literal)) = (literal_place(node), node.literal()) else {
        return;
    };
    let area = area + (corner - Point::ORIGIN);
    boxed(frame, area, text(symbols, literal), true, opacity);
}

/// A value in its box, muted while nobody wrote it.
fn boxed(frame: &mut Frame, area: Rectangle, content: String, written: bool, opacity: f32) {
    let at = area.position();
    let shape = Path::rounded_rectangle(at, area.size(), 3.0.into());
    let colors = theme::colors();
    frame.fill(&shape, colors.canvas.scale_alpha(opacity));
    frame.stroke(
        &shape,
        Stroke::default().with_color(colors.node_border.scale_alpha(opacity)),
    );
    frame.fill_text(canvas::Text {
        content: fitted_title(content, area.width - 2.0 * INSET, SIZE),
        position: Point::new(at.x + INSET, at.y + 2.0),
        size: SIZE.into(),
        color: if written { colors.text } else { colors.muted }.scale_alpha(opacity),
        shaping: iced::advanced::text::Shaping::Advanced,
        ..Default::default()
    });
}

/// The value written at `point` of `node`, if one is, and its box.
pub(in crate::graph) fn hit(
    view: &GraphView<'_>,
    node: &Node,
    point: Point,
) -> Option<(Slot, Rectangle)> {
    view.symbols?;
    let corner = super::super::geometry::origin(node) - Point::ORIGIN;
    let written = Slot::editable_literal(node).and_then(|_| literal_place(node));
    let literal = written.map(|area| (Slot::Literal(node.id()), area));
    let inputs = node
        .inputs()
        .iter()
        .enumerate()
        .filter_map(|(index, spec)| {
            node.incoming_from(spec.pin).is_none().then_some(())?;
            let input = Endpoint {
                node: node.id(),
                pin: spec.pin,
            };
            Some((Slot::Input(input), place(node, index)?))
        });
    let mut values = literal.into_iter().chain(inputs);
    values.find_map(|(slot, area)| {
        let area = area + corner;
        area.contains(point).then_some((slot, area))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use visual::graph::{
        AbilityNode, Counters, Edit, GraphData, GraphError, Kind, NodeId, NodeRecord, Position,
        Properties, Service, Session,
    };

    fn placed(kind: Kind) -> Result<(Session, NodeId), GraphError> {
        let mut session = Session::new(2, 4)?;
        let id = session
            .apply(session.revision(), Edit::Add(kind, Position::new(0, 0)))?
            .ok_or(GraphError::MissingNode)?;
        Ok((session, id))
    }

    fn area(kind: Kind, index: usize) -> Result<(f32, Option<Rectangle>), GraphError> {
        let (session, id) = placed(kind)?;
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        Ok((size(node).width, place(node, index)))
    }

    #[test]
    fn a_shared_row_keeps_the_value_clear_of_the_output() -> Result<(), GraphError> {
        let (width, area) = area(Kind::Subtract, 0)?;
        let output = Kind::Subtract.outputs().first();
        let output = output.ok_or(GraphError::InvalidPin)?;
        let start = width - 13.0 - (3.0 * 5.4 + 4.0) - title_width(output.label(), 11.5);
        assert!(area.is_some_and(|area| area.x + area.width < start));
        Ok(())
    }

    #[test]
    fn a_row_without_room_or_of_execution_has_no_value() -> Result<(), GraphError> {
        assert_eq!(area(Kind::Reroute, 0)?.1, None);
        assert_eq!(area(Kind::Branch, 0)?.1, None);
        Ok(())
    }

    #[test]
    fn long_input_names_keep_their_values() -> Result<(), GraphError> {
        // A node of a service: only a graph that is read can hold one.
        let record = NodeRecord {
            id: 0,
            kind: Kind::Service(Service::Ability(AbilityNode::Apply), None),
            title: None,
            position: Position::new(0, 0),
            properties: Properties::default(),
            trigger: None,
            literal: None,
            given: Default::default(),
        };
        let data = GraphData {
            counters: Counters {
                nodes: 1,
                edges: 0,
                frames: 0,
            },
            nodes: Vec::from([record]),
            edges: Vec::new(),
            frames: Vec::new(),
        };
        let session = Session::restore(&data, 2, 4).map_err(|_| GraphError::MissingNode)?;
        let node = session.graph().nodes().next();
        let node = node.ok_or(GraphError::MissingNode)?;
        for (index, input) in node.inputs().iter().enumerate() {
            let taken = Given::takes(input);
            assert_eq!(place(node, index).is_some(), taken, "{}", input.label());
        }
        Ok(())
    }

    #[test]
    fn a_literal_has_a_box_clear_of_its_output() -> Result<(), GraphError> {
        let kind = Kind::Literal(visual::graph::DataType::Float);
        let (session, id) = placed(kind)?;
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        let area = literal_place(node).ok_or(GraphError::InvalidPin)?;
        assert!(area.x + area.width < size(node).width - 80.0);
        assert_eq!(literal_place_of(Kind::Subtract)?, None);
        Ok(())
    }

    fn literal_place_of(kind: Kind) -> Result<Option<Rectangle>, GraphError> {
        let (session, id) = placed(kind)?;
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        Ok(literal_place(node))
    }

    #[test]
    fn what_is_shown_is_what_the_input_takes() -> Result<(), GraphError> {
        let (mut session, id) = placed(Kind::Subtract)?;
        let symbols = Symbols::default();
        let text = |session: &Session| {
            let node = session.graph().node(id);
            node.map(|node| shown(Some(&symbols), node, Pin::Left))
        };
        assert_eq!(text(&session).as_deref(), Some("0"));
        let input = visual::graph::Endpoint {
            node: id,
            pin: Pin::Left,
        };
        let value = Literal::parse(visual::graph::DataType::Float, "2.5");
        let value = value.map_err(|_| GraphError::InvalidLiteral)?;
        session.apply(session.revision(), Edit::Give(input, Some(value)))?;
        assert_eq!(text(&session).as_deref(), Some("2.5"));
        Ok(())
    }
}
