//! Programs the tests build to stand for the ones this system runs.

use std::fs;
use std::io;
use std::path::Path;
use std::process::Command;

/// Build the Rust `source` into the program at `place`. The compiler writes
/// it, so no process of the tests holds it open for writing when it is run.
pub(crate) fn program(place: &Path, source: &str) -> io::Result<()> {
    let written = place.with_extension("rs");
    fs::write(&written, source)?;
    let status = Command::new("rustc")
        .args(["--edition", "2024", "-D", "warnings", "-o"])
        .args([place, &written])
        .status()?;
    fs::remove_file(written)?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("the fake program does not compile"))
    }
}
