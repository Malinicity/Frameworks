//! What a widget has to be: each control by its class, and the tree they make.

use super::{
    MAX_SPAN, MAX_WIDGET_DEPTH, MAX_WIDGET_NODES, ValueRange, Widget, WidgetClass, WidgetError,
    WidgetNode, WidgetSide, is_node_name, is_short,
};
use crate::graph::MAX_TEXT;
use crate::semantic::content::PartId;
use std::collections::BTreeSet;

impl WidgetNode {
    fn admit(&self) -> Result<(), WidgetError> {
        if !is_node_name(&self.name) {
            return Err(WidgetError::Name);
        }
        if self.parent.is_none() && self.class.of_cores() {
            return Err(WidgetError::Native);
        }
        let nested = self.parent.is_some() && self.class == WidgetClass::Control;
        if self.widget.is_some() && !nested {
            return Err(WidgetError::Instance);
        }
        let edges = [self.anchors, self.offsets];
        let mut sides = edges
            .iter()
            .flat_map(|held| [held.left, held.top, held.right, held.bottom]);
        let mut sizes = [self.minimum.width, self.minimum.height].into_iter();
        if !sides.all(|held| held.get().abs() <= MAX_SPAN)
            || !sizes.all(|held| (0.0..=MAX_SPAN).contains(&held.get()))
        {
            return Err(WidgetError::Number);
        }
        let shown = self.text.is_empty() || self.class.holds_text();
        if !shown || self.text.chars().count() > MAX_TEXT {
            return Err(WidgetError::Text);
        }
        if self.theme.as_ref().is_some_and(|theme| !theme.is_sound()) {
            return Err(WidgetError::Theme);
        }
        if !is_short(&self.variation) {
            return Err(WidgetError::Variation);
        }
        if self.tooltip.chars().count() > MAX_TEXT {
            return Err(WidgetError::Tooltip);
        }
        if !self.handlers.keys().all(|held| self.class.emits(*held)) {
            return Err(WidgetError::Signal);
        }
        if self.text_align.is_some() && !self.class.aligns_text()
            || self.text_valign.is_some() && !self.class.valigns_text()
        {
            return Err(WidgetError::Alignment);
        }
        if self.follow.is_some() && self.parent.is_some() {
            return Err(WidgetError::Follow);
        }
        if self.toggle && self.class != WidgetClass::Button {
            return Err(WidgetError::Toggle);
        }
        if self.settings.pressed && !self.stays_down() {
            return Err(WidgetError::Pressed);
        }
        if let Some(texture) = &self.texture
            && !(self.class.shows_texture() && texture.is_sound())
        {
            return Err(WidgetError::Texture);
        }
        let started = self.values == ValueRange::default();
        if !(started || self.class.is_range() && self.values.is_sound()) {
            return Err(WidgetError::Values);
        }
        self.settings.admit(self.class, self.values)
    }
}

impl Widget {
    pub fn admit(&self) -> Result<(), WidgetError> {
        if self.nodes.is_empty() || self.nodes.len() > MAX_WIDGET_NODES {
            return Err(WidgetError::Size);
        }
        let mut seen = BTreeSet::new();
        let mut names = BTreeSet::new();
        // The controls that already hold the only one they can.
        let mut full = BTreeSet::new();
        // The controls the one before is in, the root first, and itself.
        let mut path: Vec<PartId> = Vec::new();
        for node in &self.nodes {
            match node.parent {
                None if path.is_empty() => {}
                None => return Err(WidgetError::Tree),
                Some(parent) => {
                    let at = path.iter().rposition(|held| *held == parent);
                    path.truncate(at.ok_or(WidgetError::Tree)? + 1);
                }
            }
            path.push(node.id);
            if path.len() > MAX_WIDGET_DEPTH {
                return Err(WidgetError::Size);
            }
            let mut named = WidgetSide::ALL
                .into_iter()
                .filter_map(|side| node.focus.get(side));
            let given = |id: PartId| id.0 != 0 && id.0 <= self.issued;
            if !given(node.id) || !seen.insert(node.id) || !named.all(given) {
                return Err(WidgetError::Identity);
            }
            node.admit()?;
            let page = node.settings.tab.map(|page| self.node(page));
            if page.is_some_and(|page| page.and_then(|page| page.parent) != Some(node.id)) {
                return Err(WidgetError::CurrentTab);
            }
            let above = node.parent.and_then(|parent| self.node(parent));
            if above.is_some_and(|held| held.widget.is_some()) {
                return Err(WidgetError::Instance);
            }
            let single = above.filter(|held| held.class.holds_one());
            if single.is_some_and(|held| !full.insert(held.id)) {
                return Err(WidgetError::OneChild);
            }
            let tabbed = above.is_some_and(|held| held.class == WidgetClass::Tab);
            if !tabbed && !node.settings.title.is_empty() {
                return Err(WidgetError::Title);
            }
            if !names.insert((node.parent, &*node.name)) {
                return Err(WidgetError::RepeatedName);
            }
        }
        Ok(())
    }
}
