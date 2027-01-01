//! The files of the generated crate that only a Debug build compiles.

use super::{SourceFile, file};

/// `trace` is written for the program; the others are the same in every game.
pub(super) fn files(trace: &str) -> [SourceFile; 6] {
    let drive = include_str!("templates/drive.rs.tmpl")
        .replace("__CLOCK_ARGUMENT__", crate::CLOCK_ARGUMENT)
        .replace("__CLOCK_LINE__", crate::CLOCK_LINE);
    [
        file("src/trace.rs", trace),
        file("src/shows.rs", include_str!("templates/shows.rs.tmpl")),
        file("src/drive.rs", &drive),
        file("src/calls.rs", include_str!("templates/calls.rs.tmpl")),
        file("src/mouse.rs", include_str!("templates/mouse.rs.tmpl")),
        file(
            "src/pictures.rs",
            include_str!("templates/pictures.rs.tmpl"),
        ),
    ]
}
