#![forbid(unsafe_code)]

mod access;
mod graph;
mod icons;
mod storage;
mod studio;
mod theme;

fn main() -> iced::Result {
    iced::application(studio::App::new, studio::App::update, studio::App::view)
        .subscription(studio::App::subscription)
        .title("")
        .theme(|_: &studio::App| theme::theme())
        .default_font(iced::Font::with_name("Segoe UI"))
        .window(iced::window::Settings {
            size: iced::Size::new(1648.0, 928.0),
            // Assistive technology is attached first. The window is shown after.
            visible: cfg!(not(windows)),
            exit_on_close_request: false,
            ..iced::window::Settings::default()
        })
        .antialiasing(true)
        .run()
}
