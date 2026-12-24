//! A widget tree: one root control and the controls under it, in the order
//! they are read, each after its parent, so a subtree is a run. Nothing here
//! is run.

mod arrange;
mod class;
mod edit;
mod nest;
mod shown;

pub use arrange::{Area, Areas, Grip, WidgetGesture};
pub use class::{FocusMode, MouseFilter, SizeFlags, Sizing, WidgetClass, WidgetSide, WidgetSignal};
pub use edit::{WidgetEdit, WidgetProperty};
pub use shown::{TextureFile, ThemeFile, ValueRange};

use super::PartId;
use crate::graph::{Float, MAX_TEXT, SymbolId};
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
    pub visible: bool,
    /// Whether a button stays down when it is pressed, and tells of it.
    pub toggle: bool,
    pub texture: Option<TextureFile>,
    /// The values of a bar; the starting ones for any other class.
    pub values: ValueRange,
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
}

/// What a control names that is not there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WidgetFault {
    Focus {
        node: PartId,
        side: WidgetSide,
    },
    Handler {
        node: PartId,
        signal: WidgetSignal,
    },
    /// An instance of a widget that is not there.
    Instance {
        node: PartId,
    },
    /// An instance that makes its widget hold itself.
    Round {
        node: PartId,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WidgetError {
    Size,
    Tree,
    Root,
    Cycle,
    Place,
    MissingNode,
    Name,
    RepeatedName,
    Number,
    Text,
    Variation,
    Tooltip,
    Theme,
    Signal,
    Toggle,
    Texture,
    Values,
    Identity,
    Instance,
    Round,
}

impl WidgetError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::Size => "A widget holds 1 to 256 controls, at most 16 levels deep.",
            Self::Tree => "A widget has one root, and every other control follows its parent.",
            Self::Root => "The root of a widget stays: it cannot be removed, moved or duplicated.",
            Self::Cycle => "A control cannot be moved into itself or into what it holds.",
            Self::Place => "There is no such place among the controls of that parent.",
            Self::MissingNode => "That control is not in the widget.",
            Self::Name => {
                "A control name has 1–64 characters, without control characters or . : @ / \" %."
            }
            Self::RepeatedName => "Another control under the same parent has that name.",
            Self::Number => {
                "Anchors and offsets are at most a million either way, and a minimum size is from zero to a million."
            }
            Self::Text => "Only a Button or a Label holds text, of at most 4096 characters.",
            Self::Variation => {
                "A theme type variation has at most 64 characters, without control characters."
            }
            Self::Tooltip => "A tooltip has at most 4096 characters.",
            Self::Theme => "A theme is a file of the project: res://…",
            Self::Signal => "The class of this control does not have that signal.",
            Self::Toggle => "Only a Button has a toggle mode.",
            Self::Texture => {
                "Only a TextureRect shows a texture, of a file of the project: res://…"
            }
            Self::Values => {
                "Only a ProgressBar has values, and its value is from the minimum to the maximum."
            }
            Self::Identity => "The controls cannot be told apart: identities ran out or repeat.",
            Self::Instance => {
                "An instance of a widget is a Control under another, and holds no controls of its own."
            }
            Self::Round => "A widget cannot hold itself, directly or through the widgets it holds.",
        }
    }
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
            visible: true,
            toggle: false,
            texture: None,
            values: ValueRange::default(),
            theme: None,
            variation: "".into(),
            clip: false,
            tooltip: "".into(),
            mouse: None,
            focus_mode: None,
            focus: Focus::default(),
            handlers: BTreeMap::new(),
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

    fn admit(&self) -> Result<(), WidgetError> {
        if !is_node_name(&self.name) {
            return Err(WidgetError::Name);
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
        if self.toggle && self.class != WidgetClass::Button {
            return Err(WidgetError::Toggle);
        }
        let shows = self.class == WidgetClass::TextureRect;
        if let Some(texture) = &self.texture
            && !(shows && texture.is_sound())
        {
            return Err(WidgetError::Texture);
        }
        let bar = self.class == WidgetClass::ProgressBar;
        let started = self.values == ValueRange::default();
        if !(started || bar && self.values.is_sound()) {
            return Err(WidgetError::Values);
        }
        Ok(())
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

    pub fn admit(&self) -> Result<(), WidgetError> {
        if self.nodes.is_empty() || self.nodes.len() > MAX_WIDGET_NODES {
            return Err(WidgetError::Size);
        }
        let mut seen = BTreeSet::new();
        let mut names = BTreeSet::new();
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
            let above = node.parent.and_then(|parent| self.node(parent));
            if above.is_some_and(|held| held.widget.is_some()) {
                return Err(WidgetError::Instance);
            }
            if !names.insert((node.parent, &*node.name)) {
                return Err(WidgetError::RepeatedName);
            }
        }
        Ok(())
    }
}
