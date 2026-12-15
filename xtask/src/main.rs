use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, ExitCode};

fn cargo(args: &[&str]) -> io::Result<()> {
    let status = Command::new("cargo").args(args).status()?;
    if !status.success() {
        return Err(io::Error::other(format!("cargo {args:?}: {status}")));
    }
    Ok(())
}

fn source_limits(path: &Path) -> io::Result<()> {
    for item in fs::read_dir(path)? {
        let item = item?;
        let path = item.path();
        if item.file_type()?.is_dir() {
            source_limits(&path)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let count = fs::read_to_string(&path)?.lines().count();
            if count > 450 {
                return Err(io::Error::other(format!(
                    "{}: {count} lines exceeds 450",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

fn check() -> io::Result<()> {
    source_limits(Path::new("crates/visual/src"))?;
    source_limits(Path::new("crates/godot/src"))?;
    cargo(&["fmt", "--all", "--", "--check"])?;
    // Clippy performs the compiler checks for the same targets and features.
    cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--all-features",
        "--",
        "-D",
        "warnings",
    ])
}

fn test() -> io::Result<()> {
    cargo(&["test", "--workspace", "--all-features"])
}

fn run() -> io::Result<()> {
    match env::args().nth(1).as_deref() {
        Some("check") => check(),
        Some("test") => test(),
        Some("verify") => {
            check()?;
            test()
        }
        _ => Err(io::Error::other("usage: cargo xtask check|test|verify")),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
