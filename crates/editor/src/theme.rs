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

pub const TITLE: Color = Color::from_rgb(0.094, 0.094, 0.098);
pub const DOCK: Color = Color::from_rgb(0.106, 0.106, 0.110);
pub const SELECTED: Color = Color::from_rgb(0.251, 0.212, 0.165);
pub const NODE: Color = Color::from_rgb(0.125, 0.129, 0.129);
pub const NODE_BORDER: Color = Color::from_rgb(0.384, 0.388, 0.376);
pub const DATA: Color = Color::from_rgb(0.651, 0.796, 0.533);
pub const GRID: Color = Color::from_rgb(0.161, 0.161, 0.161);
pub const MAJOR_GRID: Color = Color::from_rgb(0.212, 0.212, 0.212);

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
    style.border.color = ACCENT.scale_alpha(0.4);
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
