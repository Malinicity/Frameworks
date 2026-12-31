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
    Grid,
    Scroll,
    HSlider,
    VSlider,
    CheckBox,
    CheckButton,
    Tab,
    NinePatch,
    RichText,
    LineEdit,
    Option,
    /// Shows the items of a bag on its cells. It is a class of the cores of the game and not
    /// of the engine, so it is the one control a game without items cannot have.
    ItemGrid,
}

impl WidgetClass {
    pub const ALL: [Self; 21] = [
        Self::Control,
        Self::Panel,
        Self::Label,
        Self::Button,
        Self::TextureRect,
        Self::ProgressBar,
        Self::HBox,
        Self::VBox,
        Self::Margin,
        Self::Grid,
        Self::Scroll,
        Self::HSlider,
        Self::VSlider,
        Self::CheckBox,
        Self::CheckButton,
        Self::Tab,
        Self::NinePatch,
        Self::RichText,
        Self::LineEdit,
        Self::Option,
        Self::ItemGrid,
    ];

    /// The name of the class it is in a running game, which is also how it is written.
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
            Self::Grid => "GridContainer",
            Self::Scroll => "ScrollContainer",
            Self::HSlider => "HSlider",
            Self::VSlider => "VSlider",
            Self::CheckBox => "CheckBox",
            Self::CheckButton => "CheckButton",
            Self::Tab => "TabContainer",
            Self::NinePatch => "NinePatchRect",
            Self::RichText => "RichTextLabel",
            Self::LineEdit => "LineEdit",
            Self::Option => "OptionButton",
            Self::ItemGrid => "ItemGrid",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|held| held.engine_class() == word)
    }

    /// Whether its class is one of the cores of the game and not of the engine.
    pub const fn of_cores(self) -> bool {
        matches!(self, Self::ItemGrid)
    }

    pub const fn holds_text(self) -> bool {
        matches!(
            self,
            Self::Label
                | Self::Button
                | Self::CheckBox
                | Self::CheckButton
                | Self::RichText
                | Self::LineEdit
        )
    }

    /// Whether it has a minimum, a maximum and a value.
    pub const fn is_range(self) -> bool {
        matches!(self, Self::ProgressBar | Self::HSlider | Self::VSlider)
    }

    pub const fn shows_texture(self) -> bool {
        matches!(self, Self::TextureRect | Self::NinePatch)
    }

    /// Whether it came after the first form of a widget.
    pub(super) const fn later(self) -> bool {
        !matches!(
            self,
            Self::Control
                | Self::Panel
                | Self::Label
                | Self::Button
                | Self::TextureRect
                | Self::ProgressBar
                | Self::HBox
                | Self::VBox
                | Self::Margin
        )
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
            WidgetSignal::ButtonDown | WidgetSignal::ButtonUp | WidgetSignal::Pressed => matches!(
                self,
                Self::Button | Self::CheckBox | Self::CheckButton | Self::Option
            ),
            WidgetSignal::Toggled => {
                matches!(self, Self::Button | Self::CheckBox | Self::CheckButton)
            }
            WidgetSignal::Changed | WidgetSignal::ValueChanged => self.is_range(),
            WidgetSignal::ItemSelected => matches!(self, Self::Option),
            WidgetSignal::TextChanged | WidgetSignal::TextSubmitted => {
                matches!(self, Self::LineEdit)
            }
            WidgetSignal::TabChanged => matches!(self, Self::Tab),
            WidgetSignal::ItemFocused
            | WidgetSignal::ItemActivated
            | WidgetSignal::ItemMoved
            | WidgetSignal::MoveRefused => matches!(self, Self::ItemGrid),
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
    ItemSelected,
    TextChanged,
    TextSubmitted,
    TabChanged,
    ItemFocused,
    ItemActivated,
    ItemMoved,
    MoveRefused,
}

impl WidgetSignal {
    pub const ALL: [Self; 21] = [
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
        Self::ItemSelected,
        Self::TextChanged,
        Self::TextSubmitted,
        Self::TabChanged,
        Self::ItemFocused,
        Self::ItemActivated,
        Self::ItemMoved,
        Self::MoveRefused,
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
            Self::ItemSelected => "item_selected",
            Self::TextChanged => "text_changed",
            Self::TextSubmitted => "text_submitted",
            Self::TabChanged => "tab_changed",
            Self::ItemFocused => "item_focused",
            Self::ItemActivated => "item_activated",
            Self::ItemMoved => "item_moved",
            Self::MoveRefused => "move_refused",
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

/// Where a control draws its text along the width of its rectangle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
    /// Stretched to both ends.
    Fill,
}

impl TextAlign {
    pub const ALL: [Self; 4] = [Self::Left, Self::Center, Self::Right, Self::Fill];

    pub const fn word(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
            Self::Fill => "fill",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.word() == word)
    }
}

/// Where a control draws its text along the height of its rectangle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TextValign {
    Top,
    Center,
    Bottom,
    Fill,
}

impl TextValign {
    pub const ALL: [Self; 4] = [Self::Top, Self::Center, Self::Bottom, Self::Fill];

    pub const fn word(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Center => "center",
            Self::Bottom => "bottom",
            Self::Fill => "fill",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.word() == word)
    }
}

impl WidgetClass {
    /// Whether it says where its text is drawn along its width.
    pub const fn aligns_text(self) -> bool {
        matches!(
            self,
            Self::Label
                | Self::Button
                | Self::CheckBox
                | Self::CheckButton
                | Self::Option
                | Self::LineEdit
                | Self::RichText
        )
    }

    /// Whether it says where its text is drawn along its height.
    pub const fn valigns_text(self) -> bool {
        matches!(self, Self::Label | Self::RichText)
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
