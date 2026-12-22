//! The commands without a window, run as the program: what they admit, what they
//! leave and how they end. The state folder is one of the test's own, and the
//! project has no documents, so no engine is started.

use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type Outcome = Result<(), Box<dyn Error>>;

const REFUSED: &str = "has not been allowed to run";

struct Desk(PathBuf);

impl Desk {
    fn new(name: &str) -> Result<Self, Box<dyn Error>> {
        let id = std::process::id().to_string();
        let folder = ["frameworks-cli-", name, "-", &id].concat();
        let root = std::env::temp_dir().join(folder);
        fs::create_dir_all(root.join("state"))?;
        fs::write(root.join("engine.exe"), "not a program")?;
        Ok(Self(root))
    }

    fn project(&self, name: &str) -> Result<PathBuf, Box<dyn Error>> {
        let folder = self.0.join(name);
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("project.godot"), "config_version=5\n")?;
        Ok(folder)
    }

    fn preferences(&self) -> PathBuf {
        self.0.join("state").join("preferences.txt")
    }

    /// Remember the grant of `project`, as the editor writes it.
    fn trust(&self, project: &Path) -> Outcome {
        let root = fs::canonicalize(project)?;
        let root = root.to_str().ok_or("not text")?;
        let text = ["frameworks-preferences 1\ntrusted ", root, "\n"].concat();
        fs::write(self.preferences(), text)?;
        Ok(())
    }

    /// Whether the command ended well, and what it said.
    fn run(
        &self,
        command: &str,
        project: &Path,
        more: &[&OsStr],
    ) -> Result<(bool, String), Box<dyn Error>> {
        let output = Command::new(env!("CARGO_BIN_EXE_editor"))
            .arg(command)
            .arg("--project")
            .arg(project)
            .arg("--godot")
            .arg(self.0.join("engine.exe"))
            .args(["--profile", "debug"])
            .args(more)
            .env("FRAMEWORKS_STATE", self.0.join("state"))
            .stdin(Stdio::null())
            .output()?;
        let said = [output.stdout, output.stderr].concat();
        Ok((
            output.status.success(),
            String::from_utf8_lossy(&said).into_owned(),
        ))
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

fn names(folder: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort_unstable();
    Ok(names)
}

#[test]
fn a_remembered_grant_admits_its_project_without_the_flag_and_no_other() -> Outcome {
    let desk = Desk::new("remembered")?;
    let known = desk.project("Mi jard\u{ed}n \u{5ead}")?;
    let other = desk.project("other")?;
    desk.trust(&known)?;
    let remembered = fs::read(desk.preferences())?;

    let (well, said) = desk.run("compile", &known, &[])?;
    assert!(
        well && said.contains("The project has no documents"),
        "{said}"
    );
    let (well, said) = desk.run("compile", &other, &[])?;
    assert!(!well && said.contains(REFUSED), "{said}");
    let (well, said) = desk.run("compile", &other, &[OsStr::new("--trust")])?;
    assert!(well, "{said}");

    // The flag is remembered nowhere, and no project file is made.
    assert_eq!(fs::read(desk.preferences())?, remembered);
    for project in [known, other] {
        assert_eq!(names(&project)?, ["project.godot"]);
    }
    Ok(())
}

#[test]
fn an_export_that_is_not_made_ends_with_a_failure_and_leaves_no_output() -> Outcome {
    let desk = Desk::new("export")?;
    let game = desk.project("game")?;
    let output = desk.0.join("out").join("game.exe");
    let more = [
        OsStr::new("--preset"),
        OsStr::new("Windows"),
        OsStr::new("--output"),
        output.as_os_str(),
    ];
    let (well, said) = desk.run("export", &game, &more)?;
    assert!(!well && said.contains(REFUSED), "{said}");

    // Admitted by its grant, it fails for a reason of its own.
    desk.trust(&game)?;
    let (well, said) = desk.run("export", &game, &more)?;
    assert!(!well && !said.contains(REFUSED), "{said}");
    let (well, said) = desk.run("export", &game, &[OsStr::new("surplus")])?;
    assert!(!well && said.contains("surplus"), "{said}");
    assert!(!output.exists());
    assert_eq!(names(&game)?, ["project.godot"]);
    Ok(())
}
