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

pub struct Runner {
    dir: PathBuf,
    report: File,
    cargo: PathBuf,
}

impl Runner {
    pub fn new() -> io::Result<Self> {
        let dir = PathBuf::from("artifacts/local");
        fs::create_dir_all(&dir)?;
        let report = File::create(dir.join("verify.log"))?;
        let cargo = env::var_os("CARGO")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("cargo"));
        Ok(Self { dir, report, cargo })
    }

    pub fn note(&mut self, message: &str) -> io::Result<()> {
        println!("{message}");
        writeln!(self.report, "{message}")?;
        self.report.flush()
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
        let path = self.dir.join(format!("{name}.log"));
        self.note(&format!(
            "Running {program:?} {args:?}; output: {}",
            path.display()
        ))?;
        let output = File::create(&path)?;
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::from(output.try_clone()?))
            .stderr(Stdio::from(output))
            .spawn()?;
        let start = Instant::now();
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
                return Err(failure(format!("{name}: timed out after {seconds}s")));
            }
            thread::sleep(Duration::from_millis(100));
        };
        let captured = String::from_utf8_lossy(&fs::read(&path)?).into_owned();
        self.note(&captured)?;
        if !status.success() {
            return Err(failure(format!("{name}: {status}; see {}", path.display())));
        }
        Ok(captured)
    }
}
