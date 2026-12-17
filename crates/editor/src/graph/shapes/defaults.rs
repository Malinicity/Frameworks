//! Placement of the preview value shown for an unconnected data input.

use super::{input_type_offset, title_width};
use visual::graph::{Node, ValueType};

pub(super) const SIZE: f32 = 10.0;
const GAP: f32 = 6.0;
const EDGE_INSET: f32 = 14.0;

pub(super) fn text(ty: ValueType) -> Option<&'static str> {
    match ty {
        ValueType::FLOAT => Some("0.0"),
        ValueType::INTEGER => Some("0"),
        ValueType::BOOLEAN => Some("false"),
        ValueType::TEXT => Some("\"\""),
        ValueType::Execution | ValueType::Unknown | ValueType::Data(_) => None,
    }
}

/// Right edge of the value, relative to the node's left border. An input owns
/// the whole row unless an output shares it; then the value must fit between
/// both labels or it is not drawn, so it can never paint over the output.
pub(super) fn right_edge(node: &Node, index: usize, width: f32) -> Option<f32> {
    // The value a declaration supplies is not the default of its type.
    if node.kind().symbol().is_some() {
        return None;
    }
    let input = node.inputs().get(index)?;
    let value = text(input.ty)?;
    let Some(output) = node.outputs().get(index) else {
        return Some(width - EDGE_INSET);
    };
    let type_end = input_type_offset(input.label()) + title_width(input.ty.label(), 9.0);
    let badge = if output.ty == ValueType::Execution {
        0.0
    } else {
        output.ty.label().len() as f32 * 5.4 + 4.0
    };
    let output_start = width - 13.0 - badge - title_width(output.label(), 11.5);
    let right = type_end + GAP + title_width(value, SIZE);
    (right + GAP <= output_start).then_some(right)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::geometry::size;
    use visual::graph::{Edit, GraphError, Kind, Position, Session};

    fn edge(kind: Kind, index: usize) -> Result<(f32, Option<f32>), GraphError> {
        let mut session = Session::new(2, 4)?;
        let id = session
            .apply(session.revision(), Edit::Add(kind, Position::new(0, 0)))?
            .ok_or(GraphError::MissingNode)?;
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        let width = size(node).width;
        Ok((width, right_edge(node, index, width)))
    }

    #[test]
    fn input_without_a_sharing_output_uses_the_right_edge() -> Result<(), GraphError> {
        let (width, right) = edge(Kind::Compare, 1)?;
        assert_eq!(right, Some(width - EDGE_INSET));
        Ok(())
    }

    #[test]
    fn shared_row_keeps_the_value_clear_of_the_output_label() -> Result<(), GraphError> {
        let (width, right) = edge(Kind::Subtract, 0)?;
        let output = Kind::Subtract
            .outputs()
            .first()
            .ok_or(GraphError::InvalidPin)?;
        let start = width - 13.0 - (3.0 * 5.4 + 4.0) - title_width(output.label(), 11.5);
        assert!(right.is_some_and(|right| right < start));
        Ok(())
    }

    #[test]
    fn shared_row_without_room_omits_the_value() -> Result<(), GraphError> {
        assert_eq!(edge(Kind::Reroute, 0)?.1, None);
        Ok(())
    }
}
