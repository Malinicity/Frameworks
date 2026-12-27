//! The one source of interface colors: a typed choice between the approved
//! dark palette and its high-contrast variant.

use iced::widget::{button, container};
use iced::{Border, Color, Theme};
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Contrast {
    #[default]
    Standard,
    High,
}

impl Contrast {
    pub const fn toggled(self) -> Self {
        match self {
            Self::Standard => Self::High,
            Self::High => Self::Standard,
        }
    }

    pub const fn colors(self) -> &'static Colors {
        match self {
            Self::Standard => &STANDARD,
            Self::High => &HIGH,
        }
    }
}

#[derive(Debug)]
pub struct Colors {
    pub canvas: Color,
    pub shell: Color,
    pub panel: Color,
    pub raised: Color,
    pub control: Color,
    pub border: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    /// What has the severity of a warning, apart from what is only chosen.
    pub warning: Color,
    /// The pins of text.
    pub string: Color,
    pub green: Color,
    pub red: Color,
    pub title: Color,
    pub dock: Color,
    pub selected: Color,
    pub selected_border: Color,
    pub tab: Color,
    pub split: Color,
    pub node: Color,
    /// What fills the body of a node: what is behind only hints through it.
    pub node_body: Color,
    pub node_border: Color,
    pub data: Color,
    pub grid: Color,
    pub major_grid: Color,
    /// Under the pointer, on what is already raised.
    pub hover: Color,
}

/// The layers stand apart as Unreal's `FStyleColors` set them: what is sunken
/// and the lines between panels are darker than the panels, and what can be
/// pressed, its outline and what is chosen are lighter.
static STANDARD: Colors = Colors {
    canvas: Color::from_rgb8(17, 17, 17),
    shell: Color::from_rgb8(28, 28, 29),
    panel: Color::from_rgb8(36, 36, 37),
    raised: Color::from_rgb8(52, 52, 54),
    control: Color::from_rgb8(44, 44, 46),
    border: Color::from_rgb8(78, 78, 81),
    text: Color::from_rgb8(214, 212, 208),
    muted: Color::from_rgb8(184, 181, 176),
    accent: Color::from_rgb8(228, 228, 233),
    warning: Color::from_rgb8(224, 178, 112),
    string: Color::from_rgb8(214, 112, 196),
    green: Color::from_rgb8(138, 185, 154),
    red: Color::from_rgb8(215, 132, 128),
    title: Color::from_rgb8(21, 21, 22),
    dock: Color::from_rgb8(27, 27, 28),
    selected: Color::from_rgb8(72, 72, 78),
    selected_border: Color::from_rgb8(228, 228, 233),
    tab: Color::from_rgb8(30, 30, 31),
    split: Color::from_rgb8(10, 10, 10),
    node: Color::from_rgb8(36, 37, 37),
    node_body: Color::from_rgba8(40, 41, 42, 0.93),
    node_border: Color::from_rgb8(112, 113, 110),
    data: Color::from_rgb8(166, 203, 136),
    grid: Color::from_rgb8(34, 34, 34),
    major_grid: Color::from_rgb8(49, 49, 49),
    hover: Color::from_rgb8(71, 71, 74),
};

/// Same graphite and accent, with darker surfaces and lighter text,
/// borders and semantic hues.
static HIGH: Colors = Colors {
    canvas: Color::from_rgb8(8, 8, 8),
    shell: Color::from_rgb8(12, 12, 12),
    panel: Color::from_rgb8(16, 16, 16),
    raised: Color::from_rgb8(26, 26, 26),
    control: Color::from_rgb8(18, 18, 18),
    border: Color::from_rgb8(140, 137, 130),
    text: Color::from_rgb8(255, 255, 255),
    muted: Color::from_rgb8(222, 219, 212),
    accent: Color::from_rgb8(255, 255, 255),
    warning: Color::from_rgb8(240, 192, 122),
    string: Color::from_rgb8(255, 150, 232),
    green: Color::from_rgb8(166, 222, 184),
    red: Color::from_rgb8(255, 156, 150),
    title: Color::from_rgb8(6, 6, 6),
    dock: Color::from_rgb8(10, 10, 10),
    selected: Color::from_rgb8(62, 62, 68),
    selected_border: Color::from_rgb8(255, 255, 255),
    tab: Color::from_rgb8(14, 14, 14),
    split: Color::from_rgb8(0, 0, 0),
    node: Color::from_rgb8(12, 12, 12),
    node_body: Color::from_rgb8(12, 12, 12),
    node_border: Color::from_rgb8(184, 184, 178),
    data: Color::from_rgb8(190, 230, 156),
    grid: Color::from_rgb8(38, 38, 38),
    major_grid: Color::from_rgb8(72, 72, 72),
    hover: Color::from_rgb8(66, 66, 70),
};

/// Presentation-only preference. Written by the studio's update and read while
/// building widgets and painting; no document or domain state depends on it.
static HIGH_CONTRAST: AtomicBool = AtomicBool::new(false);

pub fn contrast() -> Contrast {
    if HIGH_CONTRAST.load(Ordering::Relaxed) {
        Contrast::High
    } else {
        Contrast::Standard
    }
}

pub fn set_contrast(contrast: Contrast) {
    HIGH_CONTRAST.store(contrast == Contrast::High, Ordering::Relaxed);
}

pub fn colors() -> &'static Colors {
    contrast().colors()
}

pub fn theme() -> Theme {
    let colors = colors();
    Theme::custom_with_fn(
        "Frameworks",
        iced::theme::Palette {
            background: colors.shell,
            text: colors.text,
            primary: colors.accent,
            success: colors.green,
            warning: colors.warning,
            danger: colors.red,
        },
        |palette| {
            let mut derived = iced::theme::palette::Extended::generate(palette);
            // What iced paints behind the selected text of a field would be
            // too light to read on: it takes the color of what is chosen.
            derived.primary.weak = iced::theme::palette::Pair::new(colors.selected, colors.text);
            derived
        },
    )
}

pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(colors().panel.into()),
        border: Border {
            color: colors().border,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    }
}

pub fn control(_: &Theme, status: button::Status) -> button::Style {
    let c = colors();
    let (background, text_color, border) = match status {
        button::Status::Active => (c.control, c.text, c.border),
        button::Status::Hovered => (c.raised, c.text, c.accent),
        button::Status::Pressed => (c.border, c.text, c.accent),
        button::Status::Disabled => (c.shell, c.muted, c.border),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            color: border,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    }
}

pub fn surface(color: Color) -> container::Style {
    container::Style {
        background: Some(color.into()),
        ..Default::default()
    }
}

pub fn flat(_: &Theme, status: button::Status) -> button::Style {
    let c = colors();
    let disabled = match contrast() {
        Contrast::Standard => c.muted.scale_alpha(0.45),
        Contrast::High => c.muted.scale_alpha(0.65),
    };
    let (background, text_color) = match status {
        button::Status::Active => (Color::TRANSPARENT, c.text),
        button::Status::Hovered => (c.raised, c.text),
        button::Status::Pressed => (c.selected, c.accent),
        button::Status::Disabled => (Color::TRANSPARENT, disabled),
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            radius: 5.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A row of a list that lies on a popup, which is already raised: under the
/// pointer it needs a color of its own to stand out.
pub fn menu_row(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = flat(theme, status);
    if status == button::Status::Hovered {
        style.background = Some(colors().hover.into());
    }
    style
}

/// Selection carries a border as well as its colors.
pub fn selected(theme: &Theme, status: button::Status) -> button::Style {
    let c = colors();
    let mut style = flat(theme, status);
    style.background = Some(c.selected.into());
    style.text_color = c.accent;
    style.border.color = c.selected_border;
    style.border.width = match contrast() {
        Contrast::Standard => 1.0,
        Contrast::High => 2.0,
    };
    style
}

/// The button that takes a decision forward; disabled, it looks it.
pub fn primary(theme: &Theme, status: button::Status) -> button::Style {
    match status {
        button::Status::Disabled => {
            let mut style = control(theme, status);
            style.text_color = flat(theme, status).text_color;
            style
        }
        _ => selected(theme, status),
    }
}

/// Something to press that stands out from what it is on, before the pointer
/// is over it: a tab, a row of a tree. What cannot be pressed has no body.
pub fn raised(theme: &Theme, status: button::Status) -> button::Style {
    let c = colors();
    let (background, border) = match status {
        button::Status::Active => (c.raised, c.border),
        button::Status::Hovered => (c.border, c.accent),
        button::Status::Pressed => (c.selected, c.accent),
        button::Status::Disabled => return flat(theme, status),
    };
    button::Style {
        background: Some(background.into()),
        text_color: c.text,
        border: Border {
            color: border,
            width: 1.0,
            radius: 4.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.65),
            offset: iced::Vector::new(0.0, 2.0),
            blur_radius: 4.0,
        },
        ..Default::default()
    }
}

/// A tab: round at the top and square where it meets what it opens.
pub fn tab(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = if active {
            selected(theme, status)
        } else {
            raised(theme, status)
        };
        style.border.radius = iced::border::top(6.0);
        style
    }
}

/// A sunken box that holds a list to pick from.
pub fn well(_: &Theme) -> container::Style {
    container::Style {
        background: Some(colors().canvas.into()),
        border: Border {
            color: colors().border,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    }
}

pub fn divider(_: &Theme) -> container::Style {
    surface(colors().border)
}

pub fn popup(_: &Theme) -> container::Style {
    container::Style {
        background: Some(colors().raised.into()),
        border: Border {
            color: colors().node_border,
            width: 1.0,
            radius: 6.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.5),
            offset: iced::Vector::new(0.0, 5.0),
            blur_radius: 15.0,
        },
        ..Default::default()
    }
}

/// The body of a dialog or entry window.
pub fn window(_: &Theme) -> container::Style {
    container::Style {
        background: Some(colors().panel.into()),
        border: Border {
            color: colors().border,
            width: 1.0,
            radius: 6.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.6),
            offset: iced::Vector::new(0.0, 14.0),
            blur_radius: 36.0,
        },
        ..Default::default()
    }
}

/// The title bar of a window, rounded where the window is.
pub fn window_title(_: &Theme) -> container::Style {
    rounded(colors().title, iced::border::top(5.0))
}

/// The bar of answers of a window, rounded where the window is.
pub fn window_foot(_: &Theme) -> container::Style {
    rounded(colors().shell, iced::border::bottom(5.0))
}

/// The bar over a group of fields.
pub fn category(_: &Theme) -> container::Style {
    surface(colors().raised)
}

fn rounded(color: Color, radius: iced::border::Radius) -> container::Style {
    container::Style {
        border: Border {
            radius,
            ..Default::default()
        },
        ..surface(color)
    }
}

/// A category bar that opens and closes what is under it.
pub fn fold(_: &Theme, status: button::Status) -> button::Style {
    let c = colors();
    let (text_color, border) = match status {
        button::Status::Hovered => (c.text, c.selected_border),
        button::Status::Pressed => (c.accent, c.selected_border),
        _ => (c.text, Color::TRANSPARENT),
    };
    button::Style {
        background: Some(c.raised.into()),
        text_color,
        border: Border {
            color: border,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..Default::default()
    }
}

/// The interface font: what this system offers as its sans serif.
pub const INTERFACE: iced::Font = iced::Font::DEFAULT;

/// The font of code.
pub const CODE: iced::Font = iced::Font::MONOSPACE;

/// The weight of a name that heads something.
pub fn strong() -> iced::Font {
    iced::Font {
        weight: iced::font::Weight::Semibold,
        ..INTERFACE
    }
}

pub fn scrim(_: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(iced::Color::from_rgba8(5, 7, 10, 0.72).into()),
        ..Default::default()
    }
}

/// The same button with the keyboard focus ring.
pub fn ringed(mut style: button::Style) -> button::Style {
    style.border.color = colors().text;
    style.border.width = 2.0;
    style
}
