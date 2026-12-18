//! Everything besides the generated files that decides what Cargo builds.
//!
//! The same source built by another compiler, against another engine or with
//! other flags is another library, so it is another generation.

use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

/// The variable the engine bindings read to find the executable.
pub(crate) const ENGINE: &str = "GDRUST_GODOT_BIN";

/// What a tool says about itself, run where the build runs so that a toolchain
/// override of the directory counts.
fn said(program: &str, arguments: &[&str], dir: &Path) -> io::Result<String> {
    let output = Command::new(program)
        .args(arguments)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("a tool that reports its version failed"));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn tool(variable: &str, fallback: &'static str) -> String {
    match std::env::var(variable) {
        Ok(program) => program,
        Err(_) => String::from(fallback),
    }
}

fn counts(name: &str) -> bool {
    matches!(
        name,
        "RUSTFLAGS"
            | "CARGO_ENCODED_RUSTFLAGS"
            | "RUSTC"
            | "RUSTC_WRAPPER"
            | "RUSTC_WORKSPACE_WRAPPER"
    ) || ["CARGO_BUILD_", "CARGO_PROFILE_", "CARGO_TARGET_"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

/// The text that stands for the toolchain (compiler, Cargo and the target it
/// builds for, which `rustc -vV` states as the host), the engine the bindings
/// are generated from, and the options Cargo reads from the environment.
pub(crate) fn fingerprint(dir: &Path, engine: Option<&Path>) -> io::Result<String> {
    let mut text = said(&tool("RUSTC", "rustc"), &["-vV"], dir)?;
    text.push_str(&said(&tool("CARGO", "cargo"), &["-vV"], dir)?);
    match engine
        .map(|path| path.as_os_str().to_owned())
        .or_else(|| std::env::var_os(ENGINE))
    {
        Some(engine) => {
            let size = std::fs::metadata(&engine)?.len();
            let version = said(&engine.to_string_lossy(), &["--version"], dir)?;
            text.push_str(&["engine ", &version, " ", &size.to_string(), "\n"].concat());
        }
        None => text.push_str("engine none\n"),
    }
    let mut options: Vec<(String, String)> =
        std::env::vars().filter(|(name, _)| counts(name)).collect();
    options.sort();
    for (name, value) in options {
        text.push_str(&[&name, "=", &value, "\n"].concat());
    }
    Ok(text)
}
