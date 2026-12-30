//! The files of the generated crate that only a Debug build compiles.

use super::{SourceFile, file};

/// `trace` is written for the program; the others are the same in every game.
pub(super) fn files(trace: &str) -> [SourceFile; 3] {
    [
        file("src/trace.rs", trace),
        file("src/shows.rs", include_str!("templates/shows.rs.tmpl")),
        file("src/drive.rs", include_str!("templates/drive.rs.tmpl")),
    ]
}
