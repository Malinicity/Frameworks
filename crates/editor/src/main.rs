#![forbid(unsafe_code)]

mod graph;
mod studio;
mod theme;

fn main() -> iced::Result {
    iced::application(studio::App::new, studio::App::update, studio::App::view)
        .title("Frameworks")
        .theme(|_: &studio::App| theme::theme())
        .window_size((1440.0, 900.0))
        .antialiasing(true)
        .run()
}
