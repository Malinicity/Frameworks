#![forbid(unsafe_code)]

mod access;
mod graph;
mod headless;
mod icons;
mod storage;
mod studio;
mod theme;

// The compiler's own test documents, which the iteration is measured on. They
// name `crate::support`, so they are declared at the root.
#[cfg(test)]
#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
#[cfg(test)]
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

fn main() -> std::process::ExitCode {
    if let Some(code) = headless::run() {
        return code;
    }
    match window() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(_) => std::process::ExitCode::FAILURE,
    }
}

fn window() -> iced::Result {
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
