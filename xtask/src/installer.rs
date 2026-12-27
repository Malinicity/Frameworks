//! The installer of the packaged editor: one program, the editor itself with
//! the rest of the package after it. Run without words it opens the installer
//! window; `--silent --accept-licenses` installs from a terminal.

/// The layout of the installer file, which the editor reads it with.
#[path = "../../crates/editor/src/installation/payload.rs"]
mod payload;

use crate::package::packaged;
use crate::process::{Runner, failure};
use payload::{Source, write};
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// The program of the package, which is the installer's own.
const PROGRAM: &str = "editor";

/// Write the installer of the package in `package` into `out`.
pub fn build(runner: &mut Runner, package: &Path, out: &Path) -> io::Result<()> {
    let program = package.join(PROGRAM);
    if !program.is_file() {
        return Err(failure("the package holds no editor"));
    }
    let mut names = Vec::new();
    packaged(package, "", &mut names)?;
    let mut files = Vec::new();
    for name in names.into_iter().filter(|name| name != PROGRAM) {
        let from = package.join(&name);
        let executable = fs::metadata(&from)?.permissions().mode() & 0o111 != 0;
        files.push(Source {
            path: name,
            from,
            executable,
        });
    }
    let name = ["FrameworksSetup-", env!("CARGO_PKG_VERSION")].concat();
    let installer = out.join(&name);
    write(&installer, &program, PROGRAM, &files)?;
    let size = (fs::metadata(&installer)?.len() >> 20).to_string();
    let shown = installer.to_string_lossy();
    runner.note(&["Installer in ", &shown, " · ", &size, " MiB"].concat())
}
