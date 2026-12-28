//! What only some classes of control have: the columns of a grid, the bars of
//! a scroll, the step of a range, the margins of a patch, the options of a list,
//! the title of a tab, the words a field shows while it is empty, the cell of
//! an item grid, and the state a button, a list or the tabs start in.

use super::{ValueRange, WidgetClass, WidgetError, WidgetSide};
use crate::graph::{Float, MAX_TEXT};
use crate::semantic::content::PartId;

/// The sides of a cell of an item grid, read from the one file the game reads them from.
#[path = "../../../../../rpg_godot/src/grid/cells.rs"]
pub(super) mod cells;

pub use cells::{CELL as ITEM_CELL, CELL_HINT as ITEM_CELL_HINT};

pub const MAX_WIDGET_ITEMS: usize = 256;
pub const MAX_GRID_COLUMNS: u32 = 256;
/// The widest a patch margin goes.
const MAX_MARGIN: u32 = 1_000_000;

/// Whether a `ScrollContainer` scrolls an axis, and when its bar is seen.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScrollBar {
    Disabled,
    #[default]
    Auto,
    Always,
    /// It scrolls, and its bar is never seen.
    Hidden,
}

impl ScrollBar {
    pub const ALL: [Self; 4] = [Self::Disabled, Self::Auto, Self::Always, Self::Hidden];

    pub const fn word(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Auto => "auto",
            Self::Always => "always",
            Self::Hidden => "hidden",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.word() == word)
    }
}

/// The parts of a texture a `NinePatchRect` keeps unstretched.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Margins {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl Margins {
    pub const fn get(self, side: WidgetSide) -> u32 {
        match side {
            WidgetSide::Left => self.left,
            WidgetSide::Top => self.top,
            WidgetSide::Right => self.right,
            WidgetSide::Bottom => self.bottom,
        }
    }

    pub const fn slot(&mut self, side: WidgetSide) -> &mut u32 {
        match side {
            WidgetSide::Left => &mut self.left,
            WidgetSide::Top => &mut self.top,
            WidgetSide::Right => &mut self.right,
            WidgetSide::Bottom => &mut self.bottom,
        }
    }
}

/// The settings of one class or a few; each starts as the engine's does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClassSettings {
    /// Of a `GridContainer`.
    pub columns: u32,
    /// The horizontal and the vertical bar of a `ScrollContainer`.
    pub bars: (ScrollBar, ScrollBar),
    /// Whether a `ScrollContainer` scrolls to what takes the focus.
    pub follow_focus: bool,
    /// The step of a slider or a bar; the engine's own when there is none.
    pub step: Option<Float>,
    /// Of a `NinePatchRect`.
    pub margins: Margins,
    /// The options of an `OptionButton`, in order.
    pub items: Vec<Box<str>>,
    /// The title of a page of a `TabContainer`; empty for its name.
    pub title: Box<str>,
    /// What a `LineEdit` shows while it is empty.
    pub placeholder: Box<str>,
    /// The side of a cell of an `ItemGrid`, in pixels; its own when there is none.
    pub cell: Option<u32>,
    /// Whether what stays down when pressed starts down.
    pub pressed: bool,
    /// The place of the option an `OptionButton` starts with.
    pub selected: u32,
    /// The page a `TabContainer` starts on; its first when there is none.
    pub tab: Option<PartId>,
}

impl Default for ClassSettings {
    fn default() -> Self {
        Self {
            columns: 1,
            bars: Default::default(),
            follow_focus: false,
            step: None,
            margins: Margins::default(),
            items: Vec::new(),
            title: "".into(),
            placeholder: "".into(),
            cell: None,
            pressed: false,
            selected: 0,
            tab: None,
        }
    }
}

fn short(text: &str) -> bool {
    text.chars().count() <= MAX_TEXT
}

impl ClassSettings {
    /// Whether they say nothing a control of `class` does not start with. The title,
    /// which depends on the parent, is checked with the tree.
    pub(super) fn admit(&self, class: WidgetClass, values: ValueRange) -> Result<(), WidgetError> {
        let start = Self::default();
        let grid = class == WidgetClass::Grid;
        if self.columns != start.columns
            && !(grid && (1..=MAX_GRID_COLUMNS).contains(&self.columns))
        {
            return Err(WidgetError::Columns);
        }
        let scrolls = class == WidgetClass::Scroll;
        if !scrolls && (self.bars != start.bars || self.follow_focus) {
            return Err(WidgetError::Scroll);
        }
        if let Some(step) = self.step
            && !(class.is_range() && step.get() >= 0.0)
        {
            return Err(WidgetError::Step);
        }
        let margins = self.margins;
        let sides = WidgetSide::ALL.map(|side| margins.get(side));
        if margins != start.margins
            && !(class == WidgetClass::NinePatch && sides.iter().all(|held| *held <= MAX_MARGIN))
        {
            return Err(WidgetError::Margins);
        }
        if !self.items.is_empty()
            && !(class == WidgetClass::Option
                && self.items.len() <= MAX_WIDGET_ITEMS
                && self.items.iter().all(|held| short(held)))
        {
            return Err(WidgetError::Items);
        }
        let chosen = usize::try_from(self.selected).is_ok_and(|at| at < self.items.len());
        if self.selected != start.selected && !chosen {
            return Err(WidgetError::Selected);
        }
        if self.tab.is_some() && class != WidgetClass::Tab {
            return Err(WidgetError::CurrentTab);
        }
        if !self.placeholder.is_empty()
            && !(class == WidgetClass::LineEdit && short(&self.placeholder))
        {
            return Err(WidgetError::Placeholder);
        }
        if let Some(cell) = self.cell
            && !(class == WidgetClass::ItemGrid
                && u16::try_from(cell).is_ok_and(|cell| cells::CELLS.contains(&cell)))
        {
            return Err(WidgetError::CellSize);
        }
        if !short(&self.title) {
            return Err(WidgetError::Title);
        }
        let slider = matches!(class, WidgetClass::HSlider | WidgetClass::VSlider);
        if slider && values.minimum.get() >= values.maximum.get() {
            return Err(WidgetError::Span);
        }
        Ok(())
    }
}
