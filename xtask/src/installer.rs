//! The Windows installer of the packaged editor, which Inno Setup compiles
//! from `installer/frameworks.iss`.

use crate::process::{Runner, failure};
use std::env;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

const SCRIPT: &str = "installer/frameworks.iss";

/// Where Inno Setup 6 puts its compiler: for one user, or for all of them.
const PLACES: [(&str, &str); 3] = [
    ("LOCALAPPDATA", r"Programs\Inno Setup 6\ISCC.exe"),
    ("ProgramFiles(x86)", r"Inno Setup 6\ISCC.exe"),
    ("ProgramFiles", r"Inno Setup 6\ISCC.exe"),
];

/// The compiler named by `ISCC`, else the first one installed.
fn compiler(held: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(named) = held("ISCC") {
        return Some(PathBuf::from(named));
    }
    PLACES
        .iter()
        .filter_map(|(folder, rest)| Some(Path::new(&held(folder)?).join(rest)))
        .find(|found| found.is_file())
}

/// Compile the installer of the package in `package` into `out`.
pub fn build(runner: &mut Runner, package: &Path, out: &Path) -> io::Result<()> {
    let compiler = compiler(|name| env::var_os(name))
        .ok_or_else(|| failure("Inno Setup 6 is not installed (jrsoftware.org)"))?;
    let root = env::current_dir()?;
    let define = |name: &str, value: &Path| {
        let value = root.join(value);
        ["/D", name, "=", &value.to_string_lossy()].concat()
    };
    let version = ["/DVersion=", env!("CARGO_PKG_VERSION")].concat();
    let (package, out) = (define("Package", package), define("Output", out));
    let arguments = [&*version, &package, &out, "/Qp", SCRIPT];
    runner.run("installer", &compiler, &arguments, 1800)?;
    runner.note("The installer is in target/package")
}

#[cfg(test)]
mod tests {
    use super::compiler;

    #[test]
    fn a_named_compiler_is_taken_and_none_is_invented() {
        let named = |name: &str| (name == "ISCC").then(|| "D:/tools/ISCC.exe".into());
        assert_eq!(compiler(named), Some("D:/tools/ISCC.exe".into()));
        assert_eq!(compiler(|_| None), None);
    }
}
