//! A client of `editor mcp` for the tests: the program as a process of its own,
//! one message a line, on a project in a folder of the test.

use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

pub type Outcome = Result<(), Box<dyn Error>>;

/// What a request of the current protocol says about itself.
pub const META: &str = r#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}"#;

/// The longest any answer is waited for.
const PATIENCE: Duration = Duration::from_secs(90);

pub struct Desk(pub PathBuf);

impl Drop for Desk {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

pub fn desk(name: &str) -> Result<Desk, Box<dyn Error>> {
    let id = std::process::id().to_string();
    let root = std::env::temp_dir().join(["frameworks-mcp-", name, "-", &id].concat());
    let desk = Desk(root);
    for folder in ["game", "state", "local", "roaming"] {
        fs::create_dir_all(desk.0.join(folder))?;
    }
    fs::write(
        desk.0.join("game").join("project.godot"),
        "config_version=5\n",
    )?;
    Ok(desk)
}

impl Desk {
    pub fn game(&self) -> PathBuf {
        self.0.join("game")
    }

    /// The program on the project of this desk, keeping its own files here.
    pub fn serve(&self, flags: &[&str]) -> Result<Server, Box<dyn Error>> {
        Server::start(&self.0, &self.game(), flags)
    }
}

pub struct Server {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
}

impl Drop for Server {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

impl Server {
    fn start(desk: &Path, project: &Path, flags: &[&str]) -> Result<Self, Box<dyn Error>> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_editor"))
            .args(["mcp", "--project"])
            .arg(project)
            .args(flags)
            .env("FRAMEWORKS_STATE", desk.join("state"))
            .env("LOCALAPPDATA", desk.join("local"))
            .env("APPDATA", desk.join("roaming"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let input = child.stdin.take();
        let output = child.stdout.take().ok_or("no output")?;
        let (said, lines) = channel();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if said.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            input,
            lines,
        })
    }

    pub fn send_bytes(&mut self, line: &[u8]) -> Outcome {
        let input = self.input.as_mut().ok_or("the input is closed")?;
        input.write_all(line)?;
        input.write_all(b"\n")?;
        input.flush()?;
        Ok(())
    }

    pub fn send(&mut self, line: &str) -> Outcome {
        self.send_bytes(line.as_bytes())
    }

    /// The next message the server writes.
    pub fn next(&self) -> Result<Json, Box<dyn Error>> {
        let line = self.lines.recv_timeout(PATIENCE)?;
        let held = parse_json(&line).ok_or_else(|| line.clone())?;
        assert_eq!(held.get("jsonrpc").and_then(Json::text), Some("2.0"));
        Ok(held)
    }

    /// A request of the current protocol, with `params` as its other members.
    pub fn ask(&mut self, id: u32, method: &str, params: &str) -> Result<Json, Box<dyn Error>> {
        self.send(&request(id, method, params))?;
        let held = self.next()?;
        assert_eq!(
            whole(&held, "id"),
            Some(i64::from(id)),
            "{:?}",
            held.write()
        );
        Ok(held)
    }

    pub fn call(&mut self, id: u32, tool: &str, arguments: &str) -> Result<Told, Box<dyn Error>> {
        let held = self.ask(id, "tools/call", &named(tool, arguments))?;
        Told::of(&held)
    }

    /// Close the input, as a client that is done does, and wait for the end.
    pub fn close(mut self) -> Result<Option<i32>, Box<dyn Error>> {
        self.input = None;
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait()? {
                let left = self.lines.recv_timeout(Duration::from_secs(5));
                assert!(left.is_err(), "{left:?}");
                return Ok(status.code());
            }
            if started.elapsed() > PATIENCE {
                return Err("the server did not end".into());
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}

pub fn request(id: u32, method: &str, params: &str) -> String {
    let comma = if params.is_empty() { "" } else { "," };
    [
        r#"{"jsonrpc":"2.0","id":"#,
        &id.to_string(),
        r#","method":""#,
        method,
        r#"","params":{"#,
        META,
        comma,
        params,
        "}}",
    ]
    .concat()
}

pub fn named(tool: &str, arguments: &str) -> String {
    [r#""name":""#, tool, r#"","arguments":"#, arguments].concat()
}

/// What a tool told: whether it is an error, and the answer of the interface
/// its text holds.
pub struct Told {
    pub error: bool,
    pub answer: Json,
}

impl Told {
    pub fn of(held: &Json) -> Result<Self, Box<dyn Error>> {
        let result = held.get("result");
        let result = result.ok_or_else(|| shown(held))?;
        let error = result.get("isError").and_then(Json::boolean);
        let content = result.get("content").ok_or("no content")?.list();
        let text = content.first().and_then(|first| first.get("text"));
        let text = text.and_then(Json::text).ok_or("no text")?;
        Ok(Self {
            error: error.ok_or("isError is not said")?,
            answer: parse_json(text).ok_or("the text is not JSON")?,
        })
    }

    pub fn refusal(&self) -> Option<&str> {
        assert!(self.error, "a refusal told as success");
        self.answer.get("refusal")?.get("code")?.text()
    }

    pub fn result(&self) -> Result<&Json, Box<dyn Error>> {
        let receipt = self.answer.get("receipt");
        let receipt = receipt.ok_or_else(|| shown(&self.answer))?;
        Ok(receipt.get("result").ok_or("no result")?)
    }

    /// The revision of the document the answer is about, as a request states it.
    pub fn revision(&self) -> Result<String, Box<dyn Error>> {
        let document = self.result()?.get("document").ok_or("no document")?;
        let revision = document.get("revision").and_then(Json::write);
        Ok(revision.ok_or("no revision")?)
    }
}

fn shown(held: &Json) -> String {
    match held.write() {
        Some(text) => text,
        None => String::from("a message that cannot be written"),
    }
}

/// The number `name` of `held`.
pub fn whole(held: &Json, name: &str) -> Option<i64> {
    held.get(name)?.whole()
}

/// The code of the protocol error `held` is.
pub fn code(held: &Json) -> Option<i64> {
    whole(held.get("error")?, "code")
}
