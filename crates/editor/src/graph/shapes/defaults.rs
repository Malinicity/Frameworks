//! Placement of the preview value shown for an unconnected data input.

use super::title_width;
use visual::graph::{Kind, ValueType};

pub(super) const SIZE: f32 = 10.0;
const GAP: f32 = 6.0;
const EDGE_INSET: f32 = 14.0;

pub(super) fn text(ty: ValueType) -> Option<&'static str> {
    match ty {
        ValueType::Float => Some("0.0"),
        ValueType::Boolean => Some("false"),
        ValueType::Text => Some("\"\""),
        ValueType::Execution => None,
    }
}

/// Right edge of the value, relative to the node's left border. An input owns
/// the whole row unless an output shares it; then the value must fit between
/// both labels or it is not drawn, so it can never paint over the output.
pub(super) fn right_edge(kind: Kind, index: usize, width: f32) -> Option<f32> {
    let (pin, ty) = kind.inputs().get(index)?;
    let value = text(*ty)?;
    let Some((output, output_ty)) = kind.outputs().get(index) else {
        return Some(width - EDGE_INSET);
    };
    let type_end = 17.0 + pin.label().len() as f32 * 5.7 + title_width(ty.label(), 9.0);
    let badge = if *output_ty == ValueType::Execution {
        0.0
    } else {
        output_ty.label().len() as f32 * 5.4 + 4.0
    };
    let output_start = width - 13.0 - badge - title_width(output.label(), 11.5);
    let right = type_end + GAP + title_width(value, SIZE);
    (right + GAP <= output_start).then_some(right)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::geometry::size;
    use visual::graph::{Edit, GraphError, Position, Session};

    fn width(kind: Kind) -> Result<f32, GraphError> {
        let mut session = Session::new(2, 4)?;
        let id = session
            .apply(session.revision(), Edit::Add(kind, Position::new(0, 0)))?
            .ok_or(GraphError::MissingNode)?;
        Ok(size(session.graph().node(id).ok_or(GraphError::MissingNode)?).width)
    }

    #[test]
    fn input_without_a_sharing_output_uses_the_right_edge() -> Result<(), GraphError> {
        let width = width(Kind::Compare)?;
        assert_eq!(
            right_edge(Kind::Compare, 1, width),
            Some(width - EDGE_INSET)
        );
        Ok(())
    }

    #[test]
    fn shared_row_keeps_the_value_clear_of_the_output_label() -> Result<(), GraphError> {
        let width = width(Kind::Subtract)?;
        let (output, _) = Kind::Subtract
            .outputs()
            .first()
            .ok_or(GraphError::InvalidPin)?;
        let start = width - 13.0 - (3.0 * 5.4 + 4.0) - title_width(output.label(), 11.5);
        let right = right_edge(Kind::Subtract, 0, width);
        assert!(right.is_some_and(|right| right < start));
        Ok(())
    }

    #[test]
    fn shared_row_without_room_omits_the_value() -> Result<(), GraphError> {
        assert_eq!(right_edge(Kind::Reroute, 0, width(Kind::Reroute)?), None);
        Ok(())
    }
}
