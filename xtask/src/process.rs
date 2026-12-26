use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub fn failure(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}

pub fn write_line(mut output: impl Write, message: &str) -> io::Result<()> {
    output.write_all(message.as_bytes())?;
    output.write_all(b"\n")?;
    output.flush()
}

const KILL: &str = "/usr/bin/kill";

/// End `child` and everything it started: it leads a process group of its own,
/// and the group is ended while the child is not reaped, so that its number
/// cannot name another one. A `kill` that is missing or fails is an error.
fn end_group(kill: &Path, child: &mut Child) -> io::Result<()> {
    let group = ["-", &child.id().to_string()].concat();
    let ended = Command::new(kill)
        .args(["-s", "KILL", "--", &group])
        .stdin(Stdio::null())
        .status()
        .and_then(|status| {
            if status.success() {
                return Ok(());
            }
            Err(failure(status.to_string()))
        })
        .map_err(|error| {
            failure(["its process group was not ended: ", &error.to_string()].concat())
        });
    // The child itself ends even where its group could not.
    child.kill()?;
    child.wait()?;
    ended
}

pub struct Runner {
    dir: PathBuf,
    report: File,
    cargo: PathBuf,
    godot: Option<PathBuf>,
    /// What every program started from here on is given.
    env: Vec<(&'static str, String)>,
}

impl Runner {
    pub fn new() -> io::Result<Self> {
        let dir = PathBuf::from("artifacts/local");
        fs::create_dir_all(&dir)?;
        let report = File::create(dir.join("verify.log"))?;
        let cargo = env::var_os("CARGO").map_or_else(|| PathBuf::from("cargo"), PathBuf::from);
        Ok(Self {
            dir,
            report,
            cargo,
            godot: None,
            env: Vec::new(),
        })
    }

    pub fn set_godot(&mut self, path: PathBuf) {
        self.godot = Some(path);
    }

    pub fn give(&mut self, name: &'static str, value: String) {
        self.env.push((name, value));
    }

    pub fn note(&mut self, message: &str) -> io::Result<()> {
        write_line(io::stdout().lock(), message)?;
        write_line(&mut self.report, message)
    }

    /// Say how one stage ended and how long it took.
    fn stage(&mut self, name: &str, outcome: &str, start: Instant, log: &Path) -> io::Result<()> {
        let taken = start.elapsed().as_millis().to_string();
        let log = log.to_string_lossy();
        self.note(&["STAGE ", name, " ", outcome, " ", &taken, " ms; log=", &log].concat())
    }

    pub fn cargo(&mut self, name: &str, args: &[&str]) -> io::Result<String> {
        let cargo = self.cargo.clone();
        let mut locked = args.to_vec();
        if matches!(args.first().copied(), Some("build" | "test" | "clippy")) {
            locked.insert(1, "--locked");
        }
        self.run(name, &cargo, &locked, 1800)
    }

    pub fn run(
        &mut self,
        name: &str,
        program: &Path,
        args: &[&str],
        seconds: u64,
    ) -> io::Result<String> {
        self.run_input(name, program, args, seconds, Stdio::null(), None)
    }

    pub fn run_input(
        &mut self,
        name: &str,
        program: &Path,
        args: &[&str],
        seconds: u64,
        stdin: Stdio,
        directory: Option<&Path>,
    ) -> io::Result<String> {
        let path = self.dir.join([name, ".log"].concat());
        self.note(
            &[
                "Running ",
                &program.to_string_lossy(),
                " ",
                &args.join(" | "),
                "; output: ",
                &path.to_string_lossy(),
            ]
            .concat(),
        )?;
        let output = File::create(&path)?;
        let mut command = Command::new(program);
        if let Some(directory) = directory {
            command.current_dir(directory);
        }
        if let Some(engine) = &self.godot {
            command.env("GDRUST_GODOT_BIN", engine);
        }
        command.envs(self.env.iter().map(|(name, value)| (name, value)));
        command
            .args(args)
            .process_group(0)
            .stdin(stdin)
            .stdout(Stdio::from(output.try_clone()?))
            .stderr(Stdio::from(output));
        let start = Instant::now();
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                // The launch error is what is returned, whether or not it
                // could also be written down.
                let _noted = self.stage(name, "FAIL", start, &path);
                return Err(error);
            }
        };
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if start.elapsed() >= Duration::from_secs(seconds) {
                let late = [name, ": timed out after ", &seconds.to_string(), "s"].concat();
                let ended = end_group(Path::new(KILL), &mut child);
                let captured = String::from_utf8_lossy(&fs::read(&path)?).into_owned();
                self.note(&captured)?;
                self.stage(name, "TIMEOUT", start, &path)?;
                return Err(match ended {
                    Ok(()) => failure(late),
                    Err(error) => failure([late.as_str(), "; ", &error.to_string()].concat()),
                });
            }
            thread::sleep(Duration::from_millis(100));
        };
        let captured = String::from_utf8_lossy(&fs::read(&path)?).into_owned();
        self.note(&captured)?;
        let outcome = if status.success() { "PASS" } else { "FAIL" };
        self.stage(name, outcome, start, &path)?;
        if !status.success() {
            return Err(failure(
                [
                    name,
                    ": ",
                    &status.to_string(),
                    "; see ",
                    &path.to_string_lossy(),
                ]
                .concat(),
            ));
        }
        Ok(captured)
    }
}

#[cfg(test)]
mod tests {
    use super::{Runner, end_group, write_line};
    use std::env;
    use std::fs::{self, File};
    use std::io;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::thread;
    use std::time::{Duration, Instant};

    const HELPED: &str = "XTASK_TREE_HELPER";
    const SLEEP: &str = "/usr/bin/sleep";

    /// Whether the process `pid` still runs. One that ended and waits to be
    /// reaped does not.
    fn alive(pid: &str) -> io::Result<bool> {
        match fs::read_to_string(["/proc/", pid, "/stat"].concat()) {
            Ok(stat) => Ok(stat
                .rsplit_once(')')
                .is_some_and(|(_, rest)| !rest.trim_start().starts_with(['Z', 'X']))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Started by the test below: a program that starts one of its own.
    #[test]
    #[ignore = "a helper that another test starts"]
    fn starts_a_tree() -> io::Result<()> {
        if env::var_os(HELPED).is_none() {
            return Ok(());
        }
        let mut child = Command::new(SLEEP).arg("60").spawn()?;
        let said = ["STARTED=", &child.id().to_string()].concat();
        write_line(io::stdout().lock(), &["\n", &said].concat())?;
        child.wait()?;
        Ok(())
    }

    #[test]
    fn a_program_that_takes_too_long_ends_with_all_it_started() -> io::Result<()> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/xtask-process");
        fs::create_dir_all(&dir)?;
        let mut runner = Runner {
            report: File::create(dir.join("verify.log"))?,
            dir: dir.clone(),
            cargo: PathBuf::from("cargo"),
            godot: None,
            env: vec![(HELPED, "1".to_owned())],
        };
        let args = [
            "--exact",
            "process::tests::starts_a_tree",
            "--ignored",
            "--nocapture",
        ];
        let ended = runner.run("tree", &env::current_exe()?, &args, 2);
        assert!(ended.is_err_and(|error| error.to_string() == "tree: timed out after 2s"));
        let said = fs::read_to_string(dir.join("tree.log"))?;
        let started = said
            .lines()
            .find_map(|line| line.strip_prefix("STARTED="))
            .ok_or_else(|| io::Error::other("the helper started nothing"))?;
        let began = Instant::now();
        while alive(started)? {
            assert!(began.elapsed() < Duration::from_secs(5), "{started} runs");
            thread::sleep(Duration::from_millis(20));
        }
        fs::remove_dir_all(&dir)
    }

    #[test]
    fn a_group_that_cannot_be_ended_is_an_error() -> io::Result<()> {
        for kill in ["/nonexistent/kill", "/usr/bin/false"] {
            let mut child = Command::new(SLEEP).arg("60").spawn()?;
            let pid = child.id().to_string();
            assert!(end_group(Path::new(kill), &mut child).is_err(), "{kill}");
            assert!(!alive(&pid)?, "{kill}: the program itself still ends");
        }
        Ok(())
    }
}
