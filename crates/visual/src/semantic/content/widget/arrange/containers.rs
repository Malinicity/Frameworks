//! Which classes place their children, which place among them a point is, and
//! what an arrow key does there.

use super::{Areas, PLACED, STACKED};
use crate::semantic::content::PartId;
use crate::semantic::content::widget::{Widget, WidgetClass, WidgetEdit, WidgetNode};

impl WidgetClass {
    /// Whether it places its children itself.
    pub const fn is_container(self) -> bool {
        matches!(
            self,
            Self::HBox | Self::VBox | Self::Margin | Self::Grid | Self::Scroll | Self::Tab
        )
    }

    /// Whether it holds one control and no more, as the engine scrolls one.
    pub(in crate::semantic::content::widget) const fn holds_one(self) -> bool {
        matches!(self, Self::Scroll)
    }

    /// Whether a control dropped on it goes under it.
    pub(in crate::semantic::content::widget) const fn takes_drops(self) -> bool {
        matches!(self, Self::Control | Self::Panel | Self::NinePatch) || self.is_container()
    }
}

impl Widget {
    /// Whether `parent` holds all it can: the one control of a scroll, when it
    /// is not `moved`.
    pub fn is_full(&self, parent: &WidgetNode, moved: Option<PartId>) -> bool {
        parent.class.holds_one() && self.children(parent.id).any(|held| Some(held.id) != moved)
    }

    /// Whether `node` is a page of tabs behind the first one, which is the one shown.
    pub(super) fn is_behind(&self, node: &WidgetNode) -> bool {
        let above = node.parent.and_then(|parent| self.node(parent));
        above.is_some_and(|held| {
            held.class == WidgetClass::Tab
                && self.children(held.id).next().map(|first| first.id) != Some(node.id)
        })
    }

    /// The place among the children of the container `parent` that `point` is at, `moved`
    /// not counted.
    pub(super) fn slot(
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
                // Rows are read first, then the cells of the row of the point.
                WidgetClass::Grid => {
                    area.y + area.height <= y || area.y <= y && area.x + area.width / 2.0 < x
                }
                _ => true,
            },
            None => true,
        };
        others.filter(before).count()
    }

    pub(super) fn index_among(&self, parent: PartId, node: PartId) -> Option<usize> {
        self.children(parent).position(|held| held.id == node)
    }

    /// The edit an arrow key makes on a control a container places: another place.
    pub(super) fn stepped(
        &self,
        node: PartId,
        parent: PartId,
        [across, down]: [f64; 2],
    ) -> Result<Option<WidgetEdit>, &'static str> {
        let holder = self.node(parent).ok_or(super::GONE)?;
        let step = |along: f64, by: usize| {
            if along == 0.0 {
                None
            } else {
                Some((along < 0.0, by))
            }
        };
        let columns = holder.settings.columns as usize;
        let found = match holder.class {
            WidgetClass::HBox => step(across, 1),
            WidgetClass::VBox => step(down, 1),
            WidgetClass::Grid => step(across, 1).or_else(|| step(down, columns)),
            _ => return Err(STACKED),
        };
        let (back, by) = found.ok_or(PLACED)?;
        let at = self.index_among(parent, node).ok_or(super::GONE)?;
        let to = if back {
            at.checked_sub(by)
        } else {
            at.checked_add(by)
        };
        let to = to.filter(|to| *to < self.children(parent).count());
        Ok(to.map(|to| WidgetEdit::Reorder { node, to }))
    }
}
