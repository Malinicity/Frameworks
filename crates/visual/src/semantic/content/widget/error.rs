//! Why a widget is refused, and what it names that is not there.

use super::{WidgetSide, WidgetSignal};
use crate::semantic::content::PartId;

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
    Alignment,
    Texture,
    Values,
    Identity,
    Instance,
    Round,
    Columns,
    Scroll,
    /// A second control in a `ScrollContainer`.
    OneChild,
    Step,
    /// A slider whose ends do not leave room between them.
    Span,
    Margins,
    Items,
    Title,
    Placeholder,
    CellSize,
    Pressed,
    Selected,
    CurrentTab,
    /// An item grid as the root of a widget.
    Native,
    Follow,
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
            Self::Text => {
                "Only a button, a Label, a RichTextLabel or a LineEdit holds text, of at most 4096 characters."
            }
            Self::Variation => {
                "A theme type variation has at most 64 characters, without control characters."
            }
            Self::Tooltip => "A tooltip has at most 4096 characters.",
            Self::Theme => "A theme is a file of the project: res://…",
            Self::Signal => "The class of this control does not have that signal.",
            Self::Follow => "Only the root of a widget follows an actor.",
            Self::Toggle => {
                "Only a Button has a toggle mode; a CheckBox and a CheckButton always do."
            }
            Self::Alignment => {
                "Only a Label, a RichText, a LineEdit, an Option and the buttons align their text, and only a Label and a RichText up and down."
            }
            Self::Texture => {
                "Only a TextureRect or a NinePatchRect shows a texture, of a file of the project: res://…"
            }
            Self::Values => {
                "Only a slider or a ProgressBar has values, and its value is from the minimum to the maximum."
            }
            Self::Identity => "The controls cannot be told apart: identities ran out or repeat.",
            Self::Instance => {
                "An instance of a widget is a Control under another, and holds no controls of its own."
            }
            Self::Round => "A widget cannot hold itself, directly or through the widgets it holds.",
            Self::Columns => "Only a GridContainer has columns, from 1 to 256.",
            Self::Scroll => "Only a ScrollContainer has scroll bars and follows the focus.",
            Self::OneChild => {
                "A ScrollContainer holds one control: put a container in it to hold more."
            }
            Self::Step => "Only a slider or a ProgressBar has a step, from zero.",
            Self::Span => "The minimum of a slider is less than its maximum.",
            Self::Margins => "Only a NinePatchRect has patch margins, from 0 to a million.",
            Self::Items => {
                "Only an OptionButton has options, at most 256 of at most 4096 characters."
            }
            Self::Title => {
                "Only a control in a TabContainer has a tab title, of at most 4096 characters."
            }
            Self::Placeholder => "Only a LineEdit has a placeholder, of at most 4096 characters.",
            Self::CellSize => super::specific::cells::CELL_SIZE_REFUSED,
            Self::Pressed => {
                "Only a CheckBox, a CheckButton or a Button with toggle mode starts pressed."
            }
            Self::Selected => "Only an OptionButton has a selected option, one of those it has.",
            Self::CurrentTab => "Only a TabContainer has a current tab, one of the controls in it.",
            Self::Native => "An ItemGrid goes inside a widget: a class cannot extend it.",
        }
    }
}
