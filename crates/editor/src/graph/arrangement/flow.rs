//! Columns that follow the wires (canon UX-R02). A node goes one column after
//! the furthest of those that feed it, and within a column level with the wire
//! that reaches it, pushed down only as far as it must not overlap.

use super::super::geometry::bounds;
use super::super::shapes::WireShape;
use iced::Rectangle;
use std::collections::BTreeMap;
use visual::graph::{Graph, GraphError, NodeId, Position, ValueType};

const ACROSS: f32 = 80.0;
const DOWN: f32 = 28.0;

/// A wire between two of the nodes being arranged, with the heights of its
/// ends inside each node.
struct Wire {
    from: usize,
    to: usize,
    input: usize,
    /// Whether it carries execution, which leads the layout.
    flow: bool,
    leaves: f32,
    enters: f32,
}

struct Layout {
    ids: Vec<NodeId>,
    areas: Vec<Rectangle>,
    wires: Vec<Wire>,
    column: Vec<usize>,
}

impl Layout {
    fn read(graph: &Graph, ids: &[NodeId]) -> Result<Self, GraphError> {
        let mut held = Vec::new();
        held.try_reserve_exact(ids.len())
            .map_err(|_| GraphError::Capacity)?;
        for id in ids {
            let node = graph.node(*id).ok_or(GraphError::MissingNode)?;
            held.push((bounds(node), *id));
        }
        // Where they are now decides every tie, so the same graph always
        // comes out the same.
        held.sort_unstable_by(|(a, first), (b, second)| {
            (a.x.total_cmp(&b.x))
                .then_with(|| a.y.total_cmp(&b.y))
                .then_with(|| first.cmp(second))
        });
        let (areas, ids): (Vec<_>, Vec<_>) = held.into_iter().unzip();
        let at: BTreeMap<NodeId, usize> = ids.iter().copied().zip(0..).collect();
        let mut wires = Vec::new();
        for link in graph.edges() {
            let (Some(&from), Some(&to)) = (at.get(&link.from.node), at.get(&link.to.node)) else {
                continue;
            };
            let (shape, _, input) = WireShape::resolve(graph, link)?;
            let flow = graph.stored_type(link.from, link.to)? == ValueType::Execution;
            let (Some(source), Some(target)) = (areas.get(from), areas.get(to)) else {
                return Err(GraphError::MissingNode);
            };
            wires.push(Wire {
                from,
                to,
                input,
                flow,
                leaves: shape.from.y - source.y,
                enters: shape.to.y - target.y,
            });
        }
        let column = columns(ids.len(), &wires);
        Ok(Self {
            ids,
            areas,
            wires,
            column,
        })
    }

    /// The height a node asks for: level with the execution wire into it, or else
    /// with the wire into its topmost connected input, from a node of an earlier
    /// column.
    fn level(&self, node: usize, tops: &[f32]) -> Option<f32> {
        let into = self.wires.iter().filter(|wire| {
            wire.to == node && self.column.get(wire.from) < self.column.get(wire.to)
        });
        let wire = into.min_by_key(|wire| (!wire.flow, wire.input))?;
        Some(tops.get(wire.from)? + wire.leaves - wire.enters)
    }

    /// The height that levels a node nothing feeds with what it gives to.
    fn level_back(&self, node: usize, tops: &[f32]) -> Option<f32> {
        if self.wires.iter().any(|wire| wire.to == node) {
            return None;
        }
        let out = self.wires.iter().filter(|wire| wire.from == node);
        let wire =
            out.min_by_key(|wire| (!wire.flow, self.column.get(wire.to).copied(), wire.input))?;
        Some(tops.get(wire.to)? + wire.enters - wire.leaves)
    }

    /// Stack the nodes of a column in the order of the heights they ask for.
    fn stack(&self, column: usize, wanted: impl Fn(usize) -> f32, tops: &mut [f32]) {
        let mut members: Vec<(f32, usize)> = (0..self.ids.len())
            .filter(|node| self.column.get(*node) == Some(&column))
            .map(|node| (wanted(node), node))
            .collect();
        members.sort_by(|(a, first), (b, second)| a.total_cmp(b).then_with(|| first.cmp(second)));
        let mut free = f32::NEG_INFINITY;
        for (height, node) in members {
            let top = height.max(free);
            if let (Some(held), Some(area)) = (tops.get_mut(node), self.areas.get(node)) {
                *held = top;
                free = top + area.height + DOWN;
            }
        }
    }
}

/// The column of each node. A wire that closes a loop does not count, so a
/// loop of wires has a beginning and an end like any other chain.
fn columns(count: usize, wires: &[Wire]) -> Vec<usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum Mark {
        New,
        Open,
        Done,
    }
    let mut marks = vec![Mark::New; count];
    let mut order = Vec::with_capacity(count);
    let mut kept = vec![true; wires.len()];
    let mut stack = Vec::new();
    for root in 0..count {
        stack.push((root, 0));
        while let Some((node, next)) = stack.pop() {
            if next == 0 {
                match marks.get_mut(node) {
                    Some(mark) if *mark == Mark::New => *mark = Mark::Open,
                    _ => continue,
                }
            }
            let mut out = wires.iter().enumerate().skip(next);
            if let Some((at, wire)) = out.find(|(_, wire)| wire.from == node) {
                stack.push((node, at + 1));
                match marks.get(wire.to) {
                    Some(Mark::New) => stack.push((wire.to, 0)),
                    Some(Mark::Open) => {
                        if let Some(kept) = kept.get_mut(at) {
                            *kept = false;
                        }
                    }
                    _ => {}
                }
            } else if let Some(mark) = marks.get_mut(node) {
                *mark = Mark::Done;
                order.push(node);
            }
        }
    }
    let mut column = vec![0_usize; count];
    let forward = || {
        wires
            .iter()
            .zip(&kept)
            .filter_map(|(wire, kept)| kept.then_some(wire))
    };
    for &node in order.iter().rev() {
        let past = column.get(node).map_or(0, |held| held + 1);
        for wire in forward().filter(|wire| wire.from == node) {
            if let Some(held) = column.get_mut(wire.to) {
                *held = past.max(*held);
            }
        }
    }
    // What nothing feeds sits just before the first node it gives to.
    for &node in &order {
        if forward().any(|wire| wire.to == node) {
            continue;
        }
        let next = forward()
            .filter(|wire| wire.from == node)
            .filter_map(|wire| column.get(wire.to))
            .min()
            .copied();
        if let (Some(next), Some(held)) = (next, column.get_mut(node)) {
            *held = next.saturating_sub(1);
        }
    }
    column
}

pub(super) fn arrange(
    graph: &Graph,
    ids: &[NodeId],
) -> Result<Vec<(NodeId, Position)>, GraphError> {
    let layout = Layout::read(graph, ids)?;
    let last = layout
        .column
        .iter()
        .fold(0, |last, column| last.max(*column));
    let mut tops: Vec<f32> = layout.areas.iter().map(|area| area.y).collect();
    for column in 0..=last {
        let before = tops.clone();
        let wanted = |node: usize| match layout.level(node, &before) {
            Some(level) => level,
            None => before[node],
        };
        layout.stack(column, wanted, &mut tops);
    }
    // Values are then brought level with what they are given to.
    for column in (0..=last).rev() {
        let before = tops.clone();
        let wanted = |node: usize| match layout.level_back(node, &before) {
            Some(level) => level,
            None => before[node],
        };
        layout.stack(column, wanted, &mut tops);
    }
    let mut widths = vec![0.0_f32; last + 1];
    for (area, column) in layout.areas.iter().zip(&layout.column) {
        if let Some(width) = widths.get_mut(*column) {
            *width = width.max(area.width);
        }
    }
    let mut left = layout
        .areas
        .iter()
        .map(|area| area.x)
        .fold(f32::INFINITY, f32::min);
    let mut lefts = Vec::with_capacity(widths.len());
    for width in widths {
        lefts.push(left);
        left += width + ACROSS;
    }
    let whole = |at: f32| {
        let at = f64::from(at.round());
        let held = f64::from(i32::MIN)..=f64::from(i32::MAX);
        held.contains(&at)
            .then_some(at as i32)
            .ok_or(GraphError::Exhausted)
    };
    let mut moves = Vec::with_capacity(layout.ids.len());
    for (node, id) in layout.ids.iter().enumerate() {
        let x = layout
            .column
            .get(node)
            .and_then(|column| lefts.get(*column));
        let (Some(&x), Some(&y)) = (x, tops.get(node)) else {
            return Err(GraphError::MissingNode);
        };
        moves.push((*id, Position::new(whole(x)?, whole(y)?)));
    }
    Ok(moves)
}
