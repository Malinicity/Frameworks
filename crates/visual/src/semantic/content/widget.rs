//! A widget tree: one root control and the controls under it, in the order
//! they are read, each after its parent, so a subtree is a run. Nothing here
//! is run.

mod admit;
mod arrange;
mod class;
mod edit;
mod error;
mod nest;
mod shown;
mod specific;

pub use arrange::{Area, Areas, Grip, WidgetGesture};
pub use class::{
    FocusMode, MouseFilter, SizeFlags, Sizing, TextAlign, TextValign, WidgetClass, WidgetSide,
    WidgetSignal,
};
pub use edit::{WidgetEdit, WidgetProperty};
pub use error::{WidgetError, WidgetFault};
pub use shown::{TextureFile, ThemeFile, ValueRange};
pub use specific::{
    ClassSettings, ITEM_CELL, ITEM_CELL_HINT, MAX_GRID_COLUMNS, MAX_WIDGET_ITEMS, Margins,
    ScrollBar,
};

use super::PartId;
use crate::graph::{Float, SymbolId};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_WIDGET_NODES: usize = 256;
pub const MAX_WIDGET_DEPTH: usize = 16;
/// The farthest an anchor, an offset or a minimum size goes, either way.
const MAX_SPAN: f64 = 1_000_000.0;
const MAX_WIDGET_NAME: usize = 64;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Widget {
    /// The first is the root.
    pub nodes: Vec<WidgetNode>,
    /// The last identity given to a control; none is given twice.
    pub issued: u32,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Edges {
    pub left: Float,
    pub top: Float,
    pub right: Float,
    pub bottom: Float,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Extent {
    pub width: Float,
    pub height: Float,
}

/// The control each direction moves the focus to.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Focus {
    pub left: Option<PartId>,
    pub top: Option<PartId>,
    pub right: Option<PartId>,
    pub bottom: Option<PartId>,
}

impl Focus {
    pub const fn get(self, side: WidgetSide) -> Option<PartId> {
        match side {
            WidgetSide::Left => self.left,
            WidgetSide::Top => self.top,
            WidgetSide::Right => self.right,
            WidgetSide::Bottom => self.bottom,
        }
    }

    pub const fn slot(&mut self, side: WidgetSide) -> &mut Option<PartId> {
        match side {
            WidgetSide::Left => &mut self.left,
            WidgetSide::Top => &mut self.top,
            WidgetSide::Right => &mut self.right,
            WidgetSide::Bottom => &mut self.bottom,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WidgetNode {
    pub id: PartId,
    /// Only the root has none.
    pub parent: Option<PartId>,
    pub class: WidgetClass,
    /// The widget of the project this control is an instance of: one of this document, or an
    /// import of one of another. Its class is `Control`, and it holds no controls of its own.
    pub widget: Option<SymbolId>,
    /// Different from those of the controls under the same parent.
    pub name: Box<str>,
    pub anchors: Edges,
    pub offsets: Edges,
    pub horizontal: SizeFlags,
    pub vertical: SizeFlags,
    pub minimum: Extent,
    /// Empty for a class that shows none.
    pub text: Box<str>,
    /// Without one the text is drawn as the class draws it.
    pub text_align: Option<TextAlign>,
    pub text_valign: Option<TextValign>,
    pub visible: bool,
    /// Whether a button stays down when it is pressed, and tells of it.
    pub toggle: bool,
    pub texture: Option<TextureFile>,
    /// The values of a slider or a bar; the starting ones for any other class.
    pub values: ValueRange,
    pub settings: ClassSettings,
    /// The theme of this control and of what it holds; without one it is
    /// drawn with that of what holds it, and at last with the project's.
    pub theme: Option<ThemeFile>,
    /// The theme type variation; empty for that of the class.
    pub variation: Box<str>,
    /// Whether what it holds is cut at its rectangle.
    pub clip: bool,
    /// Shown while the pointer rests on it; empty for none.
    pub tooltip: Box<str>,
    /// Without one it takes the mouse as its class does.
    pub mouse: Option<MouseFilter>,
    /// Without one it takes the focus as its class does.
    pub focus_mode: Option<FocusMode>,
    pub focus: Focus,
    /// The function each connected signal calls.
    pub handlers: BTreeMap<WidgetSignal, SymbolId>,
    /// The root only: the widget is drawn over the 3D actor it is a child of.
    pub follow: Option<Follow>,
}

/// Where a widget that follows an actor is drawn: the point `offset` of the
/// actor, as the camera sees it, holds the point `pivot` of the widget's
/// rectangle, both fractions of its size.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Follow {
    pub offset: [Float; 3],
    pub pivot: [Float; 2],
}

/// Whether the engine can give a node, or a state, this name.
pub(super) fn is_node_name(name: &str) -> bool {
    !name.is_empty() && is_short(name) && !name.contains(['.', ':', '@', '/', '"', '%'])
}

/// Whether it is at most a name long and can be written on one line.
pub(super) fn is_short(text: &str) -> bool {
    text.chars().count() <= MAX_WIDGET_NAME && !text.chars().any(char::is_control)
}

impl WidgetNode {
    pub fn new(id: PartId, parent: Option<PartId>, class: WidgetClass, name: Box<str>) -> Self {
        Self {
            id,
            parent,
            class,
            widget: None,
            name,
            anchors: Edges::default(),
            offsets: Edges::default(),
            horizontal: SizeFlags::default(),
            vertical: SizeFlags::default(),
            minimum: Extent::default(),
            text: "".into(),
            text_align: None,
            text_valign: None,
            visible: true,
            toggle: false,
            texture: None,
            values: ValueRange::default(),
            settings: ClassSettings::default(),
            theme: None,
            variation: "".into(),
            clip: false,
            tooltip: "".into(),
            mouse: None,
            focus_mode: None,
            focus: Focus::default(),
            handlers: BTreeMap::new(),
            follow: None,
        }
    }

    /// Whether it stays down when it is pressed.
    pub fn stays_down(&self) -> bool {
        match self.class {
            WidgetClass::CheckBox | WidgetClass::CheckButton => true,
            WidgetClass::Button => self.toggle,
            _ => false,
        }
    }

    /// Whether it says what the first form of a widget could not.
    pub(crate) fn dressed(&self) -> bool {
        self.theme.is_some()
            || self.clip
            || !self.tooltip.is_empty()
            || self.mouse.is_some()
            || self.focus_mode.is_some()
            || self.widget.is_some()
    }

    /// Whether it needs the newest classes of control or what only they say.
    pub(crate) fn later(&self) -> bool {
        self.class.later() || self.settings != ClassSettings::default()
    }
}

impl Default for Widget {
    /// A widget of one root control.
    fn default() -> Self {
        let root = WidgetNode::new(PartId(1), None, WidgetClass::Control, "Root".into());
        Self {
            nodes: vec![root],
            issued: 1,
        }
    }
}

impl Widget {
    pub fn node(&self, id: PartId) -> Option<&WidgetNode> {
        self.nodes.iter().find(|node| node.id == id)
    }

    /// The controls directly under `id`, in order.
    pub fn children(&self, id: PartId) -> impl Iterator<Item = &WidgetNode> {
        self.nodes
            .iter()
            .filter(move |node| node.parent == Some(id))
    }

    /// Levels from the root to the control `id`, one for the root.
    pub fn depth(&self, id: PartId) -> usize {
        let mut depth = 0;
        let mut held = self.node(id);
        while let Some(node) = held {
            depth += 1;
            let above = node.parent.filter(|_| depth <= MAX_WIDGET_DEPTH);
            held = above.and_then(|id| self.node(id));
        }
        depth
    }

    /// Every function a control of it calls.
    pub fn functions(&self) -> impl Iterator<Item = SymbolId> {
        self.nodes
            .iter()
            .flat_map(|node| node.handlers.values().copied())
    }

    /// The same with the functions it calls by their new identities.
    pub fn renamed(&mut self, symbol: &impl Fn(SymbolId) -> SymbolId) {
        for node in &mut self.nodes {
            node.widget = node.widget.map(symbol);
            for function in node.handlers.values_mut() {
                *function = symbol(*function);
            }
        }
    }

    /// What names a control it does not hold, or a function `declared` does not know.
    pub fn faults(&self, declared: impl Fn(SymbolId) -> bool) -> Vec<WidgetFault> {
        let held: BTreeSet<PartId> = self.nodes.iter().map(|node| node.id).collect();
        let mut found = Vec::new();
        for node in &self.nodes {
            let lost = WidgetSide::ALL.into_iter().filter(|side| {
                let to = node.focus.get(*side);
                to.is_some_and(|to| !held.contains(&to))
            });
            found.extend(lost.map(|side| WidgetFault::Focus {
                node: node.id,
                side,
            }));
            let calls = node.handlers.iter();
            let unknown = calls.filter(|(_, function)| !declared(**function));
            found.extend(unknown.map(|(signal, _)| WidgetFault::Handler {
                node: node.id,
                signal: *signal,
            }));
        }
        found
    }
}
