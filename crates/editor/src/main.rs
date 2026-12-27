#![forbid(unsafe_code)]

mod access;
mod api;
mod caption;
mod graph;
mod headless;
mod icons;
mod installation;
mod mcp;
mod storage;
mod strip;
mod studio;
mod theme;
mod uniform;

// The compiler's own test documents, which the iteration is measured on. They
// name `crate::support`, so they are declared at the root.
#[cfg(test)]
#[path = "../../compiler/tests/cases/corpus.rs"]
mod corpus;
#[cfg(test)]
#[path = "../../compiler/tests/cases/support.rs"]
mod support;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// What the arguments of the program ask for.
#[derive(Debug, Eq, PartialEq)]
enum Launch {
    Hub,
    /// The window, on the project whose file was named.
    Project(PathBuf),
    /// Work without a window.
    Command(Vec<OsString>),
    /// The machine interface, with what follows its name.
    Api(Vec<OsString>),
    /// The same interface as a protocol server, with what follows its name.
    Mcp(Vec<OsString>),
    /// What the installer asks, with what follows its name.
    Requirements(Vec<OsString>),
    /// Remove this installation, with what follows the name.
    Uninstall(Vec<OsString>),
}

fn route(args: Vec<OsString>) -> Launch {
    if args.is_empty() {
        return Launch::Hub;
    }
    if let [only] = args.as_slice()
        && Path::new(only).extension().is_some_and(|extension| {
            extension.eq_ignore_ascii_case(storage::manifest::PROJECT_EXTENSION)
        })
    {
        return Launch::Project(PathBuf::from(only));
    }
    match args.split_first() {
        Some((first, rest)) if first == "api" => Launch::Api(rest.to_vec()),
        Some((first, rest)) if first == "mcp" => Launch::Mcp(rest.to_vec()),
        Some((first, rest)) if first == "requirements" => Launch::Requirements(rest.to_vec()),
        Some((first, rest)) if first == "uninstall" => Launch::Uninstall(rest.to_vec()),
        _ => Launch::Command(args),
    }
}

/// Whether the words are ones an installer file takes: none, or options. It
/// also answers `requirements`, which is how it checks the machine.
fn for_setup(args: &[OsString]) -> bool {
    args.first()
        .is_none_or(|first| first.as_encoded_bytes().starts_with(b"--"))
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    if for_setup(&args) && installation::carried() {
        return installation::setup(args);
    }
    let shown = match route(args) {
        Launch::Command(words) => return headless::run(words),
        Launch::Api(words) => return api::run(words),
        Launch::Mcp(words) => return mcp::run(words),
        Launch::Requirements(words) => return studio::requirements(words),
        Launch::Uninstall(words) => return installation::uninstall(words),
        Launch::Hub => window(studio::App::new),
        Launch::Project(path) => window(move || studio::App::start(Some(path.clone()))),
    };
    match shown {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn window(boot: impl Fn() -> (studio::App, iced::Task<studio::Message>) + 'static) -> iced::Result {
    iced::application(boot, studio::App::update, studio::App::view)
        .subscription(studio::App::subscription)
        .title("Frameworks")
        .theme(|_: &studio::App| theme::theme())
        .default_font(theme::INTERFACE)
        .window(iced::window::Settings {
            // The bar the application draws comes above what it shows.
            size: iced::Size::new(1648.0, 928.0 + caption::HEIGHT as f32),
            decorations: false,
            // The desktop finds the name and icon of the application by this.
            platform_specific: iced::window::settings::PlatformSpecific {
                application_id: String::from("frameworks"),
                ..Default::default()
            },
            exit_on_close_request: false,
            icon: icons::window_icon(theme::colors().accent),
            ..iced::window::Settings::default()
        })
        .antialiasing(true)
        .run()
}

#[cfg(test)]
mod tests {
    use super::{Launch, for_setup, route};
    use std::ffi::OsString;

    fn words(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn one_project_file_opens_the_window_and_anything_else_is_a_command() {
        assert_eq!(route(Vec::new()), Launch::Hub);
        for path in [
            "/home/someone/Games/Garden Demo/Garden Demo.fwks",
            "Game.FWKS",
        ] {
            assert_eq!(route(words(&[path])), Launch::Project(path.into()));
        }
        for args in [
            &["compile"][..],
            &["Game.fwdoc"],
            &[".fwks"],
            &["Game.fwks", "Other.fwks"],
            &["compile", "Game.fwks"],
        ] {
            assert_eq!(route(words(args)), Launch::Command(words(args)));
        }
        let api = words(&["api", "--project", "a"]);
        assert_eq!(route(api), Launch::Api(words(&["--project", "a"])));
        let mcp = words(&["mcp", "--project", "a"]);
        assert_eq!(route(mcp), Launch::Mcp(words(&["--project", "a"])));
        let asked = route(words(&["requirements", "prepare"]));
        assert_eq!(asked, Launch::Requirements(words(&["prepare"])));
        let removal = route(words(&["uninstall", "--silent"]));
        assert_eq!(removal, Launch::Uninstall(words(&["--silent"])));
        assert!(for_setup(&[]) && for_setup(&words(&["--silent"])));
        assert!(!for_setup(&words(&["requirements", "prepare"])));
    }

    /// The shell hands a quoted path over as one argument, and it stays whole.
    #[test]
    fn a_path_with_spaces_and_letters_outside_ascii_is_one_project_file() {
        let path = "/home/someone/Juegos/Mi jard\u{ed}n \u{5ead}/Mi jard\u{ed}n \u{1f331}.fwks";
        assert_eq!(route(words(&[path])), Launch::Project(path.into()));
        // Cut at its spaces it would be no project file.
        let cut: Vec<&str> = path.split(' ').collect();
        assert_eq!(route(words(&cut)), Launch::Command(words(&cut)));
    }
}
