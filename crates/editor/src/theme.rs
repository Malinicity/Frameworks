use iced::widget::{button, container};
use iced::{Border, Color, Theme};

pub const CANVAS: Color = Color::from_rgb8(21, 21, 21);
pub const SHELL: Color = Color::from_rgb8(28, 28, 29);
pub const PANEL: Color = Color::from_rgb8(35, 35, 36);
pub const RAISED: Color = Color::from_rgb8(43, 43, 44);
pub const BORDER: Color = Color::from_rgb8(59, 59, 61);
pub const TEXT: Color = Color::from_rgb8(242, 240, 236);
pub const MUTED: Color = Color::from_rgb8(181, 178, 173);
pub const ACCENT: Color = Color::from_rgb8(212, 168, 106);
pub const GREEN: Color = Color::from_rgb8(138, 185, 154);
pub const RED: Color = Color::from_rgb8(215, 132, 128);

pub fn theme() -> Theme {
    Theme::custom(
        "Frameworks",
        iced::theme::Palette {
            background: SHELL,
            text: TEXT,
            primary: ACCENT,
            success: GREEN,
            warning: ACCENT,
            danger: RED,
        },
    )
}

pub fn panel(_: &Theme) -> container::Style {
    container::Style {
        background: Some(PANEL.into()),
        border: Border {
            color: BORDER,
            width: 1.0,
            radius: 4.0.into(),
        },
        ..Default::default()
    }
}

pub fn control(_: &Theme, status: button::Status) -> button::Style {
    let (background, text_color, border) = match status {
        button::Status::Active => (Color::from_rgb8(37, 37, 38), TEXT, BORDER),
        button::Status::Hovered => (PANEL, TEXT, ACCENT),
        button::Status::Pressed => (BORDER, TEXT, ACCENT),
        button::Status::Disabled => (SHELL, MUTED, BORDER),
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

pub const TITLE: Color = Color::from_rgb8(24, 24, 25);
pub const DOCK: Color = Color::from_rgb8(27, 27, 28);
pub const SELECTED: Color = Color::from_rgb8(56, 49, 42);
pub const TAB: Color = Color::from_rgb8(32, 32, 33);
pub const SPLIT: Color = Color::from_rgb8(25, 25, 25);
pub const NODE: Color = Color::from_rgb8(32, 33, 33);
pub const NODE_BORDER: Color = Color::from_rgb8(98, 99, 96);
pub const DATA: Color = Color::from_rgb8(166, 203, 136);
pub const GRID: Color = Color::from_rgb8(41, 41, 41);
pub const MAJOR_GRID: Color = Color::from_rgb8(54, 54, 54);

pub fn surface(color: Color) -> container::Style {
    container::Style {
        background: Some(color.into()),
        ..Default::default()
    }
}

pub fn flat(_: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Active => (Color::TRANSPARENT, TEXT),
        button::Status::Hovered => (RAISED, TEXT),
        button::Status::Pressed => (SELECTED, ACCENT),
        button::Status::Disabled => (Color::TRANSPARENT, MUTED.scale_alpha(0.45)),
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

pub fn selected(_: &Theme, status: button::Status) -> button::Style {
    let mut style = flat(&Theme::Dark, status);
    style.background = Some(SELECTED.into());
    style.text_color = ACCENT;
    style.border.color = Color::from_rgb8(105, 83, 59);
    style.border.width = 1.0;
    style
}

pub fn divider(_: &Theme) -> container::Style {
    surface(BORDER)
}

pub fn popup(_: &Theme) -> container::Style {
    container::Style {
        background: Some(RAISED.into()),
        border: Border {
            color: NODE_BORDER,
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

pub fn scrim(_: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(iced::Color::from_rgba8(5, 7, 10, 0.72).into()),
        ..Default::default()
    }
}

/// The same button with the keyboard focus ring.
pub fn ringed(mut style: button::Style) -> button::Style {
    style.border.color = TEXT;
    style.border.width = 2.0;
    style
}
