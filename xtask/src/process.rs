use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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
                // The Windows console wrapper may launch a child Godot process.
                // Stop the process tree, not just the wrapper.
                #[cfg(windows)]
                {
                    let pid = child.id().to_string();
                    let _result = Command::new("taskkill.exe")
                        .args(["/PID", &pid, "/T", "/F"])
                        .status();
                }
                let _result = child.kill();
                child.wait()?;
                let captured = String::from_utf8_lossy(&fs::read(&path)?).into_owned();
                self.note(&captured)?;
                self.stage(name, "TIMEOUT", start, &path)?;
                return Err(failure(
                    [name, ": timed out after ", &seconds.to_string(), "s"].concat(),
                ));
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
