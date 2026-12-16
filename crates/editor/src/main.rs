#![forbid(unsafe_code)]

mod graph;
mod icons;
mod studio;
mod theme;

fn main() -> iced::Result {
    iced::application(studio::App::new, studio::App::update, studio::App::view)
        .subscription(studio::App::subscription)
        .title("Frameworks")
        .theme(theme::theme())
        .default_font(iced::Font::with_name("Segoe UI"))
        .window_size((1648.0, 928.0))
        .antialiasing(true)
        .run()
}
