//! What a gesture on the picture of a widget means for its model: anchors, offsets, minimum
//! sizes and order, as `Control` and the containers of Godot take them. The rectangles start
//! from a picture the engine made; nothing here lays a container out.

use super::{Edges, Extent, Widget, WidgetClass, WidgetEdit, WidgetNode, WidgetProperty};
use crate::graph::Float;
use crate::semantic::content::PartId;
use std::collections::BTreeMap;

mod placed;
#[cfg(test)]
mod tests;

/// The side of a new control outside a container, as Godot's editor makes it.
const MADE: f64 = 40.0;

const GONE: &str = "That control is gone";
const UNSEEN: &str = "The picture does not show this control: build, then Show preview";
const ROOT: &str = "The root is the widget itself: its offsets are typed in its fields";
const PLACED: &str = "A container places this control by order and size flags: drag it along the container to reorder, or onto another control to take it out";
const STACKED: &str = "A MarginContainer places its children: change the size flags, or drag it onto another control to take it out";
const OUTSIDE: &str = "Drop it on a control of the widget";
const ONLY_GROWS: &str =
    "A container places this control: only its minimum size changes, from the right or bottom";
const NUMBER: &str = "That is farther than an offset goes";

/// A rectangle of the canvas of a picture.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub fn holds(self, [x, y]: [f64; 2]) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// Where each control is, those that are known.
pub type Areas = BTreeMap<PartId, Area>;

/// The sides a resize handle drags.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Grip {
    pub left: bool,
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
}

/// What was done on the picture, in canvas units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WidgetGesture {
    /// A control dragged `by`, and let go at `pointer`.
    Move {
        node: PartId,
        by: [f64; 2],
        pointer: [f64; 2],
    },
    Resize {
        node: PartId,
        grip: Grip,
        by: [f64; 2],
    },
    /// A new control of the list, dropped at `pointer`.
    Add {
        class: WidgetClass,
        pointer: [f64; 2],
    },
    /// An arrow key.
    Nudge { node: PartId, by: [f64; 2] },
}

impl WidgetClass {
    /// Whether it places its children itself.
    pub const fn is_container(self) -> bool {
        matches!(self, Self::HBox | Self::VBox | Self::Margin)
    }

    /// Whether a control dropped on it goes under it.
    const fn takes_drops(self) -> bool {
        matches!(self, Self::Control | Self::Panel) || self.is_container()
    }
}

fn number(value: f64) -> Result<Float, &'static str> {
    Float::new(value).ok_or(NUMBER)
}

/// `value` on the grid, or a whole number without one.
fn snapped(value: f64, grid: Option<f64>) -> f64 {
    match grid {
        Some(step) => (value / step).round() * step,
        None => value.round(),
    }
}

/// Where the offsets and anchors of `node` put its left, top, right and bottom in `parent`.
fn edges(node: &WidgetNode, parent: Area) -> [f64; 4] {
    let at = |from: f64, size: f64, anchor: Float, offset: Float| {
        from + anchor.get() * size + offset.get()
    };
    let (anchors, offsets) = (node.anchors, node.offsets);
    [
        at(parent.x, parent.width, anchors.left, offsets.left),
        at(parent.y, parent.height, anchors.top, offsets.top),
        at(parent.x, parent.width, anchors.right, offsets.right),
        at(parent.y, parent.height, anchors.bottom, offsets.bottom),
    ]
}

/// The offsets that put `node` at `[left, top, right, bottom]` in `parent`, its anchors kept.
fn offsets_for(node: &WidgetNode, parent: Area, to: [f64; 4]) -> Result<Edges, &'static str> {
    let [left, top, right, bottom] = to;
    let anchors = node.anchors;
    let at =
        |edge: f64, from: f64, size: f64, anchor: Float| number(edge - from - anchor.get() * size);
    Ok(Edges {
        left: at(left, parent.x, parent.width, anchors.left)?,
        top: at(top, parent.y, parent.height, anchors.top)?,
        right: at(right, parent.x, parent.width, anchors.right)?,
        bottom: at(bottom, parent.y, parent.height, anchors.bottom)?,
    })
}

/// `offsets` moved `across` and `down`.
fn shifted(offsets: Edges, [across, down]: [f64; 2]) -> Result<Edges, &'static str> {
    Ok(Edges {
        left: number(offsets.left.get() + across)?,
        top: number(offsets.top.get() + down)?,
        right: number(offsets.right.get() + across)?,
        bottom: number(offsets.bottom.get() + down)?,
    })
}

fn set(node: PartId, property: WidgetProperty) -> Option<WidgetEdit> {
    Some(WidgetEdit::Set { node, property })
}

impl Widget {
    /// The class of the container that places `node`, if one does.
    pub fn container_of(&self, node: PartId) -> Option<WidgetClass> {
        let parent = self.node(node)?.parent?;
        let class = self.node(parent)?.class;
        class.is_container().then_some(class)
    }

    /// Whether `node` is `of` or under it.
    pub fn within(&self, node: PartId, of: PartId) -> bool {
        let above = |id: &PartId| self.node(*id).and_then(|held| held.parent);
        let mut line = std::iter::successors(Some(node), above).take(self.nodes.len());
        line.any(|held| held == of)
    }

    /// Whether `node` and all above it are visible.
    fn shows(&self, node: PartId) -> bool {
        let above = |id: &PartId| self.node(*id).and_then(|held| held.parent);
        let mut line = std::iter::successors(Some(node), above).take(self.nodes.len());
        line.all(|id| self.node(id).is_some_and(|held| held.visible))
    }

    /// The control drawn on top at `point`, of those `allowed` takes.
    pub fn topmost(
        &self,
        areas: &Areas,
        point: [f64; 2],
        allowed: impl Fn(&WidgetNode) -> bool,
    ) -> Option<PartId> {
        let drawn = self.nodes.iter().rev();
        let mut over = drawn.filter(|node| {
            let area = areas.get(&node.id);
            area.is_some_and(|area| area.holds(point)) && allowed(node) && self.shows(node.id)
        });
        over.next().map(|node| node.id)
    }

    /// The place among the children of the container `parent` that `point` is at, `moved`
    /// not counted.
    fn slot(
        &self,
        areas: &Areas,
        parent: &WidgetNode,
        moved: Option<PartId>,
        [x, y]: [f64; 2],
    ) -> usize {
        let others = self.children(parent.id);
        let others = others.filter(|held| Some(held.id) != moved);
        let before = |held: &&WidgetNode| match areas.get(&held.id) {
            Some(area) => match parent.class {
                WidgetClass::HBox => area.x + area.width / 2.0 < x,
                WidgetClass::VBox => area.y + area.height / 2.0 < y,
                _ => true,
            },
            None => true,
        };
        others.filter(before).count()
    }

    fn index_among(&self, parent: PartId, node: PartId) -> Option<usize> {
        self.children(parent).position(|held| held.id == node)
    }

    /// The edit `gesture` makes, `None` when it changes nothing, or why it is refused.
    pub fn arrange(
        &self,
        areas: &Areas,
        canvas: Area,
        gesture: WidgetGesture,
        grid: Option<f64>,
    ) -> Result<Option<WidgetEdit>, &'static str> {
        match gesture {
            WidgetGesture::Move { node, by, pointer } => {
                self.moved(areas, canvas, node, (by, pointer), grid)
            }
            WidgetGesture::Resize { node, grip, by } => {
                self.resized(areas, canvas, node, (grip, by), grid)
            }
            WidgetGesture::Add { class, pointer } => {
                self.dropped(areas, canvas, class, pointer, grid)
            }
            WidgetGesture::Nudge { node, by } => self.nudged(node, by),
        }
    }

    fn moved(
        &self,
        areas: &Areas,
        canvas: Area,
        node: PartId,
        (by, pointer): ([f64; 2], [f64; 2]),
        grid: Option<f64>,
    ) -> Result<Option<WidgetEdit>, &'static str> {
        let held = self.node(node).ok_or(GONE)?;
        let parent = held.parent.ok_or(ROOT)?;
        let from = *areas.get(&node).ok_or(UNSEEN)?;
        let contained = self.container_of(node);
        let over = self.topmost(areas, pointer, |other| {
            !self.within(other.id, node) && (other.class.takes_drops() || other.id == parent)
        });
        let target = match over {
            Some(target) => target,
            None if contained.is_some() => return Err(OUTSIDE),
            None => parent,
        };
        let into = self.node(target).ok_or(GONE)?;
        if into.class.is_container() {
            let at = self.slot(areas, into, Some(node), pointer);
            if target != parent {
                return Ok(Some(WidgetEdit::Place {
                    node,
                    parent: target,
                    at: Some(at),
                    offsets: None,
                }));
            }
            return match into.class {
                WidgetClass::Margin => Err(STACKED),
                _ if self.index_among(parent, node) == Some(at) => Err(PLACED),
                _ => Ok(Some(WidgetEdit::Reorder { node, to: at })),
            };
        }
        let room = match areas.get(&target) {
            Some(room) => *room,
            None => canvas,
        };
        let [across, down] = by;
        let x = room.x + snapped(from.x + across - room.x, grid);
        let y = room.y + snapped(from.y + down - room.y, grid);
        if target == parent && contained.is_none() {
            let still = across.round() == 0.0 && down.round() == 0.0;
            let step = [x - from.x, y - from.y];
            if still || step == [0.0, 0.0] {
                return Ok(None);
            }
            let offsets = shifted(held.offsets, step)?;
            return Ok(set(node, WidgetProperty::Offsets(offsets)));
        }
        let to = [x, y, x + from.width, y + from.height];
        Ok(Some(WidgetEdit::Place {
            node,
            parent: target,
            at: None,
            offsets: Some(offsets_for(held, room, to)?),
        }))
    }

    fn resized(
        &self,
        areas: &Areas,
        canvas: Area,
        node: PartId,
        (grip, [across, down]): (Grip, [f64; 2]),
        grid: Option<f64>,
    ) -> Result<Option<WidgetEdit>, &'static str> {
        let held = self.node(node).ok_or(GONE)?;
        let from = *areas.get(&node).ok_or(UNSEEN)?;
        let Extent { width, height } = held.minimum;
        if self.container_of(node).is_some() {
            if grip.left || grip.top {
                return Err(ONLY_GROWS);
            }
            let grown = |dragged: bool, shown: f64, by: f64, kept: Float| {
                if !dragged || by.round() == 0.0 {
                    return Ok(kept);
                }
                number(snapped(shown + by, grid).max(0.0))
            };
            let wide = grown(grip.right, from.width, across, width)?;
            let tall = grown(grip.bottom, from.height, down, height)?;
            let same = wide == width && tall == height;
            let property = WidgetProperty::MinimumSize(wide, tall);
            return Ok(if same { None } else { set(node, property) });
        }
        let room = held.parent.and_then(|parent| areas.get(&parent));
        let room = match room {
            Some(room) => *room,
            None => canvas,
        };
        // The dragged side follows the pointer, never past the least size.
        let axis =
            |low: bool, high: bool, start: f64, size: f64, by: f64, from: f64, least: f64| {
                let (mut near, mut far) = (start, start + size);
                if by.round() == 0.0 || !(low || high) {
                    return None;
                }
                if low {
                    near = (from + snapped(near + by - from, grid)).min(far - least);
                }
                if high {
                    far = (from + snapped(far + by - from, grid)).max(near + least);
                }
                Some([near, far])
            };
        let wide = axis(
            grip.left,
            grip.right,
            from.x,
            from.width,
            across,
            room.x,
            width.get(),
        );
        let tall = axis(
            grip.top,
            grip.bottom,
            from.y,
            from.height,
            down,
            room.y,
            height.get(),
        );
        let [left, top, right, bottom] = edges(held, room);
        let [left, right] = match wide {
            Some(found) => found,
            None => [left, right],
        };
        let [top, bottom] = match tall {
            Some(found) => found,
            None => [top, bottom],
        };
        if wide.is_none() && tall.is_none() {
            return Ok(None);
        }
        let found = offsets_for(held, room, [left, top, right, bottom])?;
        // The offsets of an axis that was not dragged stay as they are written.
        let mut offsets = held.offsets;
        if wide.is_some() {
            (offsets.left, offsets.right) = (found.left, found.right);
        }
        if tall.is_some() {
            (offsets.top, offsets.bottom) = (found.top, found.bottom);
        }
        let same = offsets == held.offsets;
        let property = WidgetProperty::Offsets(offsets);
        Ok(if same { None } else { set(node, property) })
    }

    fn dropped(
        &self,
        areas: &Areas,
        canvas: Area,
        class: WidgetClass,
        pointer: [f64; 2],
        grid: Option<f64>,
    ) -> Result<Option<WidgetEdit>, &'static str> {
        let over = self.topmost(areas, pointer, |other| other.class.takes_drops());
        let root = self.nodes.first().map(|root| root.id);
        let target = over.or(root).ok_or(GONE)?;
        let into = self.node(target).ok_or(GONE)?;
        if into.class.is_container() {
            let at = self.slot(areas, into, None, pointer);
            return Ok(Some(WidgetEdit::Insert {
                parent: target,
                at: Some(at),
                class,
                offsets: Edges::default(),
            }));
        }
        let room = match areas.get(&target) {
            Some(room) => *room,
            None => canvas,
        };
        let [x, y] = pointer;
        let left = snapped(x - room.x, grid);
        let top = snapped(y - room.y, grid);
        let offsets = Edges {
            left: number(left)?,
            top: number(top)?,
            right: number(left + MADE)?,
            bottom: number(top + MADE)?,
        };
        Ok(Some(WidgetEdit::Insert {
            parent: target,
            at: None,
            class,
            offsets,
        }))
    }

    fn nudged(&self, node: PartId, by: [f64; 2]) -> Result<Option<WidgetEdit>, &'static str> {
        let held = self.node(node).ok_or(GONE)?;
        let parent = held.parent.ok_or(ROOT)?;
        let [across, down] = by;
        let Some(container) = self.container_of(node) else {
            let offsets = shifted(held.offsets, by)?;
            return Ok(set(node, WidgetProperty::Offsets(offsets)));
        };
        let along = match container {
            WidgetClass::HBox => across,
            WidgetClass::VBox => down,
            _ => return Err(STACKED),
        };
        if along == 0.0 {
            return Err(PLACED);
        }
        let at = self.index_among(parent, node).ok_or(GONE)?;
        let to = if along < 0.0 {
            at.checked_sub(1)
        } else {
            at.checked_add(1)
        };
        let to = to.filter(|to| *to < self.children(parent).count());
        Ok(to.map(|to| WidgetEdit::Reorder { node, to }))
    }
}
