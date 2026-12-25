//! `editor api` declares a signal only for a class.

use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Desk(PathBuf);

impl Drop for Desk {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.0));
    }
}

impl Desk {
    /// The exit code of one command that may edit, and what it answered.
    fn run(&self, verb: &str, params: &str) -> Result<(Option<i32>, String), Box<dyn Error>> {
        let request = [
            r#"{"version":1,"id":"1","verb":""#,
            verb,
            r#"","params":"#,
            params,
            "}",
        ]
        .concat();
        let mut child = Command::new(env!("CARGO_BIN_EXE_editor"))
            .args(["api", "--project"])
            .arg(self.0.join("game"))
            .arg("--allow-edit")
            .env("FRAMEWORKS_STATE", self.0.join("state"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut input = child.stdin.take().ok_or("no input")?;
        input.write_all(request.as_bytes())?;
        drop(input);
        let output = child.wait_with_output()?;
        Ok((output.status.code(), String::from_utf8(output.stdout)?))
    }
}

#[test]
fn a_signal_without_an_owner_is_refused() -> Result<(), Box<dyn Error>> {
    let id = std::process::id().to_string();
    let desk = Desk(std::env::temp_dir().join(["frameworks-api-signal-", &id].concat()));
    let game = desk.0.join("game");
    fs::create_dir_all(&game)?;
    fs::create_dir_all(desk.0.join("state"))?;
    fs::write(game.join("project.godot"), "config_version=5\n")?;
    let file = r#"{"path":"door.fwdoc","graph":"Main"}"#;
    let (code, text) = desk.run("create_document", file)?;
    assert_eq!(code, Some(0), "{text}");
    let before = fs::read_to_string(game.join("door.fwdoc"))?;

    let (code, text) = desk.run("list_graphs", r#"{"path":"door.fwdoc"}"#)?;
    assert_eq!(code, Some(0), "{text}");
    let held = parse_json(text.trim_end()).ok_or_else(|| text.clone())?;
    let revision = held
        .get("receipt")
        .and_then(|held| held.get("result"))
        .and_then(|held| held.get("document"))
        .and_then(|held| held.get("revision"))
        .and_then(Json::write)
        .ok_or("no revision")?;
    let edit = [
        r#"{"path":"door.fwdoc","revision":"#,
        &revision,
        r#","upgrade":true,"edits":[{"op":"add_symbol","sort":"signal","name":"loose"}]}"#,
    ]
    .concat();
    let (code, text) = desk.run("edit_document", &edit)?;
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("A signal belongs to a class: name it in `owner`"),
        "{text}"
    );
    assert_eq!(fs::read_to_string(game.join("door.fwdoc"))?, before);
    Ok(())
}
