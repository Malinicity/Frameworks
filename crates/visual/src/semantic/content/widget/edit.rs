//! The commands on a widget: each leaves it whole, or changes nothing.

use super::{
    Edges, Extent, FocusMode, MAX_WIDGET_NODES, Margins, MouseFilter, ScrollBar, SizeFlags,
    TextAlign, TextValign, TextureFile, ThemeFile, ValueRange, Widget, WidgetClass, WidgetError,
    WidgetNode, WidgetSide, WidgetSignal,
};
use crate::graph::{Float, SymbolId};
use crate::semantic::content::{ContentError, PartId};
use std::collections::{BTreeMap, BTreeSet};

/// Room left in a name for the number that tells it from another.
const STEM: usize = 60;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WidgetEdit {
    /// A new control under `parent`, at `at` among those there or after them.
    Add {
        parent: PartId,
        at: Option<usize>,
        class: WidgetClass,
    },
    /// Take a control and what is under it away.
    Remove {
        node: PartId,
    },
    Reparent {
        node: PartId,
        parent: PartId,
        at: Option<usize>,
    },
    /// Move a control to the place `to` among those under its parent.
    Reorder {
        node: PartId,
        to: usize,
    },
    Rename {
        node: PartId,
        name: Box<str>,
    },
    /// Copy a control and what is under it, after it, with new identities.
    Duplicate {
        node: PartId,
    },
    Set {
        node: PartId,
        property: WidgetProperty,
    },
    /// A new control that starts with `offsets`, in one command.
    Insert {
        parent: PartId,
        at: Option<usize>,
        class: WidgetClass,
        offsets: Edges,
    },
    /// Move a control under `parent`, with the offsets it takes there when they change.
    Place {
        node: PartId,
        parent: PartId,
        at: Option<usize>,
        offsets: Option<Edges>,
    },
    /// A new instance of the widget `widget` under `parent`, called after `name`, where
    /// `anchors` and `offsets` put it.
    Nest {
        parent: PartId,
        at: Option<usize>,
        widget: SymbolId,
        name: Box<str>,
        anchors: Edges,
        offsets: Edges,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WidgetProperty {
    Anchors(Edges),
    Offsets(Edges),
    Horizontal(SizeFlags),
    Vertical(SizeFlags),
    /// Width and height.
    MinimumSize(Float, Float),
    Text(Box<str>),
    Visible(bool),
    /// Whether a button stays down when it is pressed.
    Toggle(bool),
    Texture(Option<TextureFile>),
    Values(ValueRange),
    /// The theme of a control and of what it holds, or none of its own.
    Theme(Option<ThemeFile>),
    Variation(Box<str>),
    /// Whether what a control holds is cut at its rectangle.
    Clip(bool),
    Tooltip(Box<str>),
    /// Where its text is drawn across and down, or as the class draws it.
    TextAlign(Option<TextAlign>),
    TextValign(Option<TextValign>),
    /// The root only: over which point of the actor that holds it the widget is drawn.
    Follow(Option<super::Follow>),
    /// How the mouse is taken, or as the class does.
    Mouse(Option<MouseFilter>),
    /// How the focus is taken, or as the class does.
    FocusMode(Option<FocusMode>),
    Focus(WidgetSide, Option<PartId>),
    Columns(u32),
    /// The horizontal and the vertical bar of a scroll.
    Bars(ScrollBar, ScrollBar),
    FollowFocus(bool),
    Step(Option<Float>),
    Margins(Margins),
    Items(Vec<Box<str>>),
    /// The title of a page of tabs, empty for its name.
    Title(Box<str>),
    Placeholder(Box<str>),
    /// The side of a cell of an item grid, in pixels.
    CellSize(Option<u32>),
    /// Whether what stays down when pressed starts down.
    Pressed(bool),
    /// The place of the option an `OptionButton` starts with.
    Selected(u32),
    /// The page a `TabContainer` starts on, or its first.
    CurrentTab(Option<PartId>),
    /// The function a signal calls, or none.
    Handler(WidgetSignal, Option<SymbolId>),
}

impl Widget {
    /// Carry `edit` out and return the control it made, if it made one.
    pub fn apply(&mut self, edit: &WidgetEdit) -> Result<Option<PartId>, ContentError> {
        let mut next = self.clone();
        let made = next.change(edit).map_err(ContentError::Widget)?;
        next.admit().map_err(ContentError::Widget)?;
        *self = next;
        Ok(made)
    }

    fn change(&mut self, edit: &WidgetEdit) -> Result<Option<PartId>, WidgetError> {
        match edit {
            WidgetEdit::Add { parent, at, class } => {
                return self.add(*parent, *at, *class).map(Some);
            }
            WidgetEdit::Remove { node } => {
                let run = self.below_root(*node)?;
                self.nodes.drain(run);
                self.drop_gone_pages();
            }
            WidgetEdit::Reparent { node, parent, at } => self.put(*node, *parent, *at)?,
            WidgetEdit::Reorder { node, to } => {
                let parent = self.node(*node).ok_or(WidgetError::MissingNode)?.parent;
                self.put(*node, parent.ok_or(WidgetError::Root)?, Some(*to))?;
            }
            WidgetEdit::Rename { node, name } => self.node_mut(*node)?.name = name.clone(),
            WidgetEdit::Duplicate { node } => return self.duplicate(*node).map(Some),
            WidgetEdit::Set { node, property } => self.set(*node, property)?,
            WidgetEdit::Insert {
                parent,
                at,
                class,
                offsets,
            } => {
                let made = self.add(*parent, *at, *class)?;
                self.node_mut(made)?.offsets = *offsets;
                return Ok(Some(made));
            }
            WidgetEdit::Place {
                node,
                parent,
                at,
                offsets,
            } => {
                self.put(*node, *parent, *at)?;
                if let Some(offsets) = offsets {
                    self.node_mut(*node)?.offsets = *offsets;
                }
            }
            WidgetEdit::Nest {
                parent,
                at,
                widget,
                name,
                anchors,
                offsets,
            } => {
                let made = self.add(*parent, *at, WidgetClass::Control)?;
                let name = self.free_name(*parent, name);
                let node = self.node_mut(made)?;
                (node.name, node.widget) = (name, Some(*widget));
                (node.anchors, node.offsets) = (*anchors, *offsets);
                return Ok(Some(made));
            }
        }
        Ok(None)
    }

    fn index(&self, id: PartId) -> Result<usize, WidgetError> {
        let found = self.nodes.iter().position(|node| node.id == id);
        found.ok_or(WidgetError::MissingNode)
    }

    fn node_mut(&mut self, id: PartId) -> Result<&mut WidgetNode, WidgetError> {
        let found = self.nodes.iter_mut().find(|node| node.id == id);
        found.ok_or(WidgetError::MissingNode)
    }

    /// Where the control at `at` and what is under it are.
    fn run(&self, at: usize) -> std::ops::Range<usize> {
        let mut held = BTreeSet::new();
        let mut end = at;
        while let Some(node) = self.nodes.get(end) {
            if end != at && !node.parent.is_some_and(|parent| held.contains(&parent)) {
                break;
            }
            held.insert(node.id);
            end += 1;
        }
        at..end
    }

    /// The same of a control that is not the root.
    fn below_root(&self, id: PartId) -> Result<std::ops::Range<usize>, WidgetError> {
        match self.index(id)? {
            0 => Err(WidgetError::Root),
            at => Ok(self.run(at)),
        }
    }

    /// Where a control put at `at` under `parent` goes.
    fn place(&self, parent: PartId, at: Option<usize>) -> Result<usize, WidgetError> {
        let end = self.run(self.index(parent)?).end;
        let Some(at) = at else {
            return Ok(end);
        };
        let mut under = self.nodes.iter().enumerate();
        let mut under = under
            .by_ref()
            .filter(|(_, node)| node.parent == Some(parent));
        match under.nth(at) {
            Some((place, _)) => Ok(place),
            None if at == self.children(parent).count() => Ok(end),
            None => Err(WidgetError::Place),
        }
    }

    fn put(&mut self, id: PartId, parent: PartId, at: Option<usize>) -> Result<(), WidgetError> {
        let run = self.below_root(id)?;
        let target = self.index(parent)?;
        if run.contains(&target) {
            return Err(WidgetError::Cycle);
        }
        let tabbed = self.node(parent).map(|held| held.class) == Some(WidgetClass::Tab);
        let mut moved: Vec<WidgetNode> = self.nodes.drain(run).collect();
        if let Some(first) = moved.first_mut() {
            first.parent = Some(parent);
            // A title is of a page of tabs: it stays behind when the page leaves them.
            if !tabbed {
                first.settings.title = "".into();
            }
        }
        let place = self.place(parent, at)?;
        self.nodes.splice(place..place, moved);
        self.drop_gone_pages();
        Ok(())
    }

    /// A page that left its tabs is no longer the one they start on.
    fn drop_gone_pages(&mut self) {
        let parents: BTreeMap<PartId, Option<PartId>> = self
            .nodes
            .iter()
            .map(|node| (node.id, node.parent))
            .collect();
        for node in &mut self.nodes {
            let holds = |page: &PartId| parents.get(page) == Some(&Some(node.id));
            node.settings.tab = node.settings.tab.filter(holds);
        }
    }

    fn issue(&mut self) -> Result<PartId, WidgetError> {
        let next = self.issued.checked_add(1).ok_or(WidgetError::Identity)?;
        self.issued = next;
        Ok(PartId(next))
    }

    /// A name no control under `parent` has, from `base`.
    fn free_name(&self, parent: PartId, base: &str) -> Box<str> {
        let taken = |name: &str| self.children(parent).any(|node| *node.name == *name);
        if !taken(base) {
            return base.into();
        }
        let stem = base.trim_end_matches(|held: char| held.is_ascii_digit());
        let stem: String = stem.chars().take(STEM).collect();
        let mut name = String::from(base);
        let mut number = 2u32;
        while taken(&name) {
            name = [&stem, number.to_string().as_str()].concat();
            number += 1;
        }
        name.into()
    }

    fn add(
        &mut self,
        parent: PartId,
        at: Option<usize>,
        class: WidgetClass,
    ) -> Result<PartId, WidgetError> {
        let place = self.place(parent, at)?;
        let name = self.free_name(parent, class.engine_class());
        let id = self.issue()?;
        let node = WidgetNode::new(id, Some(parent), class, name);
        self.nodes.insert(place, node);
        Ok(id)
    }

    fn duplicate(&mut self, id: PartId) -> Result<PartId, WidgetError> {
        let run = self.below_root(id)?;
        let end = run.end;
        let held = self.nodes.get(run).ok_or(WidgetError::MissingNode)?;
        if self.nodes.len() + held.len() > MAX_WIDGET_NODES {
            return Err(WidgetError::Size);
        }
        let mut copies = held.to_vec();
        let mut renamed = BTreeMap::new();
        for node in &copies {
            renamed.insert(node.id, self.issue()?);
        }
        let new = |id: PartId| match renamed.get(&id) {
            Some(new) => *new,
            None => id,
        };
        for node in &mut copies {
            node.id = new(node.id);
            node.parent = node.parent.map(new);
            for side in WidgetSide::ALL {
                let slot = node.focus.slot(side);
                *slot = slot.map(new);
            }
            node.settings.tab = node.settings.tab.map(new);
        }
        let first = copies.first_mut().ok_or(WidgetError::MissingNode)?;
        let made = first.id;
        let parent = first.parent.ok_or(WidgetError::Root)?;
        first.name = self.free_name(parent, &first.name);
        self.nodes.splice(end..end, copies);
        Ok(made)
    }

    fn set(&mut self, id: PartId, property: &WidgetProperty) -> Result<(), WidgetError> {
        if let WidgetProperty::Focus(side, to) = property {
            let kept = self.node(id).and_then(|node| node.focus.get(*side));
            if let Some(to) = to.filter(|to| Some(*to) != kept) {
                self.index(to)?;
            }
        }
        let node = self.node_mut(id)?;
        match property {
            WidgetProperty::Anchors(edges) => node.anchors = *edges,
            WidgetProperty::Offsets(edges) => node.offsets = *edges,
            WidgetProperty::Horizontal(flags) => node.horizontal = *flags,
            WidgetProperty::Vertical(flags) => node.vertical = *flags,
            WidgetProperty::MinimumSize(width, height) => {
                node.minimum = Extent {
                    width: *width,
                    height: *height,
                };
            }
            WidgetProperty::Text(text) => node.text = text.clone(),
            WidgetProperty::Visible(visible) => node.visible = *visible,
            WidgetProperty::Toggle(toggle) => {
                node.toggle = *toggle;
                // A button that no longer stays down starts up.
                node.settings.pressed &= node.stays_down();
            }
            WidgetProperty::Texture(texture) => node.texture = texture.clone(),
            WidgetProperty::Values(values) => node.values = *values,
            WidgetProperty::Theme(theme) => node.theme = theme.clone(),
            WidgetProperty::Variation(variation) => node.variation = variation.clone(),
            WidgetProperty::Clip(clip) => node.clip = *clip,
            WidgetProperty::Tooltip(tooltip) => node.tooltip = tooltip.clone(),
            WidgetProperty::TextAlign(held) => node.text_align = *held,
            WidgetProperty::TextValign(held) => node.text_valign = *held,
            WidgetProperty::Follow(held) => node.follow = *held,
            WidgetProperty::Mouse(mouse) => node.mouse = *mouse,
            WidgetProperty::FocusMode(mode) => node.focus_mode = *mode,
            WidgetProperty::Focus(side, to) => *node.focus.slot(*side) = *to,
            WidgetProperty::Columns(columns) => node.settings.columns = *columns,
            WidgetProperty::Bars(across, down) => node.settings.bars = (*across, *down),
            WidgetProperty::FollowFocus(follow) => node.settings.follow_focus = *follow,
            WidgetProperty::Step(step) => node.settings.step = *step,
            WidgetProperty::Margins(margins) => node.settings.margins = *margins,
            WidgetProperty::Items(items) => {
                let held = &mut node.settings;
                held.selected = reselected(&held.items, items, held.selected);
                held.items = items.clone();
            }
            WidgetProperty::Title(title) => node.settings.title = title.clone(),
            WidgetProperty::Placeholder(text) => node.settings.placeholder = text.clone(),
            WidgetProperty::CellSize(cell) => node.settings.cell = *cell,
            WidgetProperty::Pressed(pressed) => node.settings.pressed = *pressed,
            WidgetProperty::Selected(selected) => node.settings.selected = *selected,
            WidgetProperty::CurrentTab(page) => node.settings.tab = *page,
            WidgetProperty::Handler(signal, function) => {
                if !node.class.emits(*signal) {
                    return Err(WidgetError::Signal);
                }
                match function {
                    Some(function) => node.handlers.insert(*signal, *function),
                    None => node.handlers.remove(signal),
                };
            }
        }
        Ok(())
    }
}

/// The place of the selected option once `new` are the options: it follows its
/// option when one before it is taken away, and is the first when its own is
/// taken away or its place is gone.
fn reselected(old: &[Box<str>], new: &[Box<str>], selected: u32) -> u32 {
    let Ok(at) = usize::try_from(selected) else {
        return 0;
    };
    // How many stay where they were, from the start.
    let taken = old
        .iter()
        .zip(new)
        .take_while(|(old, new)| old == new)
        .count();
    let one_taken = old.len() == new.len() + 1 && old.get(taken + 1..) == new.get(taken..);
    match one_taken {
        true if taken < at => selected.saturating_sub(1),
        true if taken == at => 0,
        _ if at < new.len() => selected,
        _ => 0,
    }
}
