use iced::widget::{button, container};
use iced::{Border, Color, Theme};

pub const CANVAS: Color = Color::from_rgb(0.082, 0.082, 0.082);
pub const SHELL: Color = Color::from_rgb(0.11, 0.11, 0.114);
pub const PANEL: Color = Color::from_rgb(0.137, 0.137, 0.141);
pub const RAISED: Color = Color::from_rgb(0.169, 0.169, 0.173);
pub const BORDER: Color = Color::from_rgb(0.231, 0.231, 0.239);
pub const TEXT: Color = Color::from_rgb(0.949, 0.941, 0.925);
pub const MUTED: Color = Color::from_rgb(0.71, 0.698, 0.678);
pub const ACCENT: Color = Color::from_rgb(0.831, 0.659, 0.416);
pub const GREEN: Color = Color::from_rgb(0.541, 0.725, 0.604);
pub const RED: Color = Color::from_rgb(0.843, 0.518, 0.502);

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
        button::Status::Active => (RAISED, TEXT, BORDER),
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
