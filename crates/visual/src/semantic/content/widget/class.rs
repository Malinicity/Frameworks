//! The closed sets a widget is written with: its classes, their signals, the
//! sides of a focus neighbor and the size flags.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WidgetClass {
    Control,
    Panel,
    Label,
    Button,
    TextureRect,
    ProgressBar,
    HBox,
    VBox,
    Margin,
}

impl WidgetClass {
    pub const ALL: [Self; 9] = [
        Self::Control,
        Self::Panel,
        Self::Label,
        Self::Button,
        Self::TextureRect,
        Self::ProgressBar,
        Self::HBox,
        Self::VBox,
        Self::Margin,
    ];

    /// The class of the engine it is, which is also how it is written.
    pub const fn engine_class(self) -> &'static str {
        match self {
            Self::Control => "Control",
            Self::Panel => "Panel",
            Self::Label => "Label",
            Self::Button => "Button",
            Self::TextureRect => "TextureRect",
            Self::ProgressBar => "ProgressBar",
            Self::HBox => "HBoxContainer",
            Self::VBox => "VBoxContainer",
            Self::Margin => "MarginContainer",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|held| held.engine_class() == word)
    }

    pub const fn holds_text(self) -> bool {
        matches!(self, Self::Label | Self::Button)
    }

    /// Whether an object of the class emits `signal`.
    pub const fn emits(self, signal: WidgetSignal) -> bool {
        match signal {
            WidgetSignal::FocusEntered
            | WidgetSignal::FocusExited
            | WidgetSignal::GuiInput
            | WidgetSignal::MouseEntered
            | WidgetSignal::MouseExited
            | WidgetSignal::Resized
            | WidgetSignal::VisibilityChanged => true,
            WidgetSignal::ButtonDown
            | WidgetSignal::ButtonUp
            | WidgetSignal::Pressed
            | WidgetSignal::Toggled => matches!(self, Self::Button),
            WidgetSignal::Changed | WidgetSignal::ValueChanged => {
                matches!(self, Self::ProgressBar)
            }
        }
    }
}

/// A signal a function can be connected to, in the order they are written.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum WidgetSignal {
    FocusEntered,
    FocusExited,
    GuiInput,
    MouseEntered,
    MouseExited,
    Resized,
    VisibilityChanged,
    ButtonDown,
    ButtonUp,
    Pressed,
    Toggled,
    Changed,
    ValueChanged,
}

impl WidgetSignal {
    pub const ALL: [Self; 13] = [
        Self::FocusEntered,
        Self::FocusExited,
        Self::GuiInput,
        Self::MouseEntered,
        Self::MouseExited,
        Self::Resized,
        Self::VisibilityChanged,
        Self::ButtonDown,
        Self::ButtonUp,
        Self::Pressed,
        Self::Toggled,
        Self::Changed,
        Self::ValueChanged,
    ];

    /// Its name in the engine.
    pub const fn word(self) -> &'static str {
        match self {
            Self::FocusEntered => "focus_entered",
            Self::FocusExited => "focus_exited",
            Self::GuiInput => "gui_input",
            Self::MouseEntered => "mouse_entered",
            Self::MouseExited => "mouse_exited",
            Self::Resized => "resized",
            Self::VisibilityChanged => "visibility_changed",
            Self::ButtonDown => "button_down",
            Self::ButtonUp => "button_up",
            Self::Pressed => "pressed",
            Self::Toggled => "toggled",
            Self::Changed => "changed",
            Self::ValueChanged => "value_changed",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.word() == word)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WidgetSide {
    Left,
    Top,
    Right,
    Bottom,
}

impl WidgetSide {
    pub const ALL: [Self; 4] = [Self::Left, Self::Top, Self::Right, Self::Bottom];

    pub const fn word(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Top => "top",
            Self::Right => "right",
            Self::Bottom => "bottom",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.word() == word)
    }
}

/// Where a control sits in the room a container gives it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Sizing {
    ShrinkBegin,
    #[default]
    Fill,
    ShrinkCenter,
    ShrinkEnd,
}

impl Sizing {
    pub const ALL: [Self; 4] = [
        Self::ShrinkBegin,
        Self::Fill,
        Self::ShrinkCenter,
        Self::ShrinkEnd,
    ];

    pub const fn word(self) -> &'static str {
        match self {
            Self::ShrinkBegin => "begin",
            Self::Fill => "fill",
            Self::ShrinkCenter => "center",
            Self::ShrinkEnd => "end",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.word() == word)
    }
}

/// Which mouse events a control takes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MouseFilter {
    /// It takes them, and nothing under or above it gets them.
    Stop,
    /// It takes them and passes them on to what holds it.
    Pass,
    Ignore,
}

impl MouseFilter {
    pub const ALL: [Self; 3] = [Self::Stop, Self::Pass, Self::Ignore];

    pub const fn word(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Pass => "pass",
            Self::Ignore => "ignore",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.word() == word)
    }
}

/// How a control can be given the focus.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FocusMode {
    Never,
    /// By the mouse alone.
    Click,
    /// By the mouse, the keyboard and a controller.
    All,
}

impl FocusMode {
    pub const ALL: [Self; 3] = [Self::Never, Self::Click, Self::All];

    pub const fn word(self) -> &'static str {
        match self {
            Self::Never => "none",
            Self::Click => "click",
            Self::All => "all",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.word() == word)
    }
}

/// The size flags of one axis.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SizeFlags {
    pub sizing: Sizing,
    /// Whether it takes a share of the room that is left over.
    pub expand: bool,
}
