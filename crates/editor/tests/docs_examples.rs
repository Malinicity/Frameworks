//! Every JSON example of `docs/llms.md`, sent in the order it is written to the
//! program itself, on a new project. An answer has to hold what the document
//! shows: an object may hold more, a list is compared whole and `"..."` stands
//! for any value. The examples of the section that builds are a session of
//! their own, run by name with the engine and its export templates.

use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

type Outcome = Result<(), Box<dyn Error>>;

const DOCUMENT: &str = include_str!("../../../docs/llms.md");
/// The heading of the section whose examples need the engine.
const BUILDS: &str = "## A session with the engine";

/// A fenced JSON block: the words after `json` and what it holds.
struct Block {
    line: usize,
    kind: String,
    flags: Vec<String>,
    held: Json,
}

/// What is wrong, at its line of the document.
fn at_line(line: usize, why: &str) -> String {
    ["line ", &line.to_string(), ": ", why].concat()
}

/// The blocks of the section that builds, or with `engine` false all others.
fn blocks(engine: bool) -> Result<Vec<Block>, Box<dyn Error>> {
    let mut found = Vec::new();
    let mut lines = DOCUMENT.lines().enumerate();
    let mut building = false;
    while let Some((at, line)) = lines.next() {
        if line.starts_with("## ") {
            building = line == BUILDS;
        }
        let Some(words) = line.strip_prefix("```json") else {
            continue;
        };
        let line = at + 1;
        let mut words = words.split_whitespace().map(str::to_owned);
        let kind = words.next();
        let kind = kind.ok_or_else(|| at_line(line, "the block says no kind"))?;
        let body: Vec<&str> = lines
            .by_ref()
            .map(|(_, held)| held)
            .take_while(|held| *held != "```")
            .collect();
        let held = parse_json(&body.join("\n"));
        let held = held.ok_or_else(|| at_line(line, "not JSON"))?;
        if building == engine {
            found.push(Block {
                line,
                kind,
                flags: words.collect(),
                held,
            });
        }
    }
    Ok(found)
}

/// What earlier answers gave that later requests refer to.
#[derive(Default)]
struct Given {
    first: Option<Json>,
    revision: Option<Json>,
    undo: Option<Json>,
    hash: Option<Json>,
    proposal: Option<Json>,
}

impl Given {
    fn filled(&self, held: &Json) -> Result<Json, Box<dyn Error>> {
        let named = |held: &Option<Json>| held.clone().ok_or("nothing gave that value yet");
        Ok(match held {
            Json::Text(word) if word == "$first" => named(&self.first)?,
            Json::Text(word) if word == "$revision" => named(&self.revision)?,
            Json::Text(word) if word == "$undo" => named(&self.undo)?,
            Json::Text(word) if word == "$hash" => named(&self.hash)?,
            Json::Text(word) if word == "$proposal" => named(&self.proposal)?,
            Json::List(items) => {
                let items = items.iter().map(|item| self.filled(item));
                Json::List(items.collect::<Result<_, _>>()?)
            }
            Json::Object(members) => {
                let members = members
                    .iter()
                    .map(|(name, held)| Ok((name.clone(), self.filled(held)?)));
                Json::Object(members.collect::<Result<_, Box<dyn Error>>>()?)
            }
            other => other.clone(),
        })
    }

    fn keep(&mut self, answer: &Json) {
        let result = answer.get("receipt").and_then(|held| held.get("result"));
        let document = result.and_then(|held| held.get("document"));
        let revision = document.and_then(|held| held.get("revision"));
        if let Some(revision) = revision.filter(|held| **held != Json::Null) {
            self.revision = Some(revision.clone());
            self.first.get_or_insert_with(|| revision.clone());
        }
        let undo = result.and_then(|held| held.get("undo"));
        if let Some(params) = undo.and_then(|held| held.get("params")) {
            self.undo = Some(params.clone());
        }
        for (name, kept) in [
            ("content_hash", &mut self.hash),
            ("proposal", &mut self.proposal),
        ] {
            let held = result.and_then(|held| held.get(name));
            if let Some(held) = held.filter(|held| **held != Json::Null) {
                *kept = Some(held.clone());
            }
        }
    }
}

/// Where `answer` does not hold what `shown` says, if anywhere.
fn differs(shown: &Json, answer: &Json, at: &str) -> Option<String> {
    match (shown, answer) {
        (Json::Text(word), _) if word == "..." => None,
        (Json::Object(members), Json::Object(_)) => members.iter().find_map(|(name, held)| {
            let at = [at, ".", name].concat();
            match answer.get(name) {
                Some(found) => differs(held, found, &at),
                None => Some([&at, " is missing"].concat()),
            }
        }),
        (Json::List(shown), Json::List(found)) if shown.len() == found.len() => {
            let mut pairs = shown.iter().zip(found).enumerate();
            pairs.find_map(|(index, (shown, found))| {
                let at = [at, "[", &index.to_string(), "]"].concat();
                differs(shown, found, &at)
            })
        }
        _ if shown == answer => None,
        _ => Some([at, " is not what is shown"].concat()),
    }
}

/// A project of one session with the state folder and the engine of it.
struct Desk {
    root: PathBuf,
    /// What `$engine` and `$godot` stand for.
    engine: PathBuf,
    /// Whether the whole folder goes when the test ends.
    temporary: bool,
}

impl Drop for Desk {
    fn drop(&mut self) {
        if self.temporary {
            drop(fs::remove_dir_all(&self.root));
        }
    }
}

fn desk() -> Result<Desk, Box<dyn Error>> {
    let id = std::process::id().to_string();
    let desk = Desk {
        root: std::env::temp_dir().join(["frameworks-docs-", &id].concat()),
        // Any file will do for the engine: no example starts it.
        engine: PathBuf::from(env!("CARGO_BIN_EXE_editor")),
        temporary: true,
    };
    fs::create_dir_all(desk.root.join("game"))?;
    fs::create_dir_all(desk.root.join("state"))?;
    fs::write(
        desk.root.join("game").join("project.godot"),
        "config_version=5\n",
    )?;
    Ok(desk)
}

const SETTINGS: &str =
    "config_version=5\n\n[application]\nconfig/name=\"Docs\"\nrun/main_scene=\"res://main.tscn\"\n";
const SCENE: &str = "[gd_scene format=3]\n\n[node name=\"Main\" type=\"Node\"]\n";
const PRESET: &str = "[preset.0]\nname=\"Game\"\nplatform=\"Windows Desktop\"\nrunnable=true\nexport_filter=\"all_resources\"\nexport_path=\"build/game.exe\"\nscript_export_mode=2\n\n[preset.0.options]\nbinary_format/architecture=\"x86_64\"\n";

/// A desk that builds. Its folder stays under `target`, so that what Cargo
/// built is there for the next run; the project in it is new each time. The
/// engine is a self-contained copy, which keeps what it writes beside it.
fn building_desk() -> Result<Desk, Box<dyn Error>> {
    let shared = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    let target = std::path::absolute(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target"))?;
    let templates = std::env::var_os("FRAMEWORKS_AOT_TEMPLATES");
    let templates = templates.map_or_else(|| target.join("templates"), PathBuf::from);
    let root = target.join("editor-docs");
    let desk = Desk {
        engine: root.join("engine").join("godot.exe"),
        root,
        temporary: false,
    };
    let game = desk.root.join("game");
    if game.exists() {
        fs::remove_dir_all(&game)?;
    }
    fs::create_dir_all(game.join("build"))?;
    fs::create_dir_all(desk.root.join("state"))?;
    fs::create_dir_all(desk.root.join("engine"))?;
    fs::copy(shared, &desk.engine)?;
    fs::write(desk.root.join("engine").join("._sc_"), "")?;
    let mut preset = String::from(PRESET);
    for kind in ["debug", "release"] {
        let file = templates.join(["windows_", kind, "_x86_64.exe"].concat());
        if !file.is_file() {
            return Err("an export template is missing".into());
        }
        let file = file.to_string_lossy().replace('\\', "/");
        preset.extend(["custom_template/", kind, "=\"", &file, "\"\n"]);
    }
    for (name, text) in [
        ("project.godot", SETTINGS),
        ("main.tscn", SCENE),
        ("hall.tscn", SCENE),
        ("Game.fwks", "frameworks-project 1\n"),
        ("export_presets.cfg", &preset),
    ] {
        fs::write(game.join(name), text)?;
    }
    Ok(desk)
}

impl Desk {
    fn start(&self, adapter: &str, flags: &[String]) -> Result<Child, Box<dyn Error>> {
        let state = self.root.join("state");
        let flags = flags.iter().map(|flag| match flag.as_str() {
            "$engine" | "$godot" => self.engine.as_os_str(),
            other => other.as_ref(),
        });
        let child = Command::new(env!("CARGO_BIN_EXE_editor"))
            .args([adapter, "--project"])
            .arg(self.root.join("game"))
            .args(flags)
            .env("FRAMEWORKS_STATE", &state)
            .env("LOCALAPPDATA", &state)
            .env("APPDATA", &state)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        Ok(child)
    }

    /// One request of `editor api`: its exit code and its answer.
    fn api(&self, flags: &[String], request: &str) -> Result<(Option<i32>, Json), Box<dyn Error>> {
        let mut child = self.start("api", flags)?;
        let mut input = child.stdin.take().ok_or("no input")?;
        input.write_all(request.as_bytes())?;
        drop(input);
        let output = child.wait_with_output()?;
        let text = String::from_utf8(output.stdout)?;
        let answer = parse_json(text.trim_end()).ok_or_else(|| text.clone())?;
        Ok((output.status.code(), answer))
    }

    /// One message to a server of its own, which ends once it has answered.
    fn mcp(&self, flags: &[String], message: &str) -> Result<Json, Box<dyn Error>> {
        let mut child = self.start("mcp", flags)?;
        let mut input = child.stdin.take().ok_or("no input")?;
        input.write_all(message.as_bytes())?;
        input.write_all(b"\n")?;
        input.flush()?;
        let mut line = String::new();
        BufReader::new(child.stdout.take().ok_or("no output")?).read_line(&mut line)?;
        drop(input);
        child.wait()?;
        Ok(parse_json(line.trim_end()).ok_or_else(|| line.clone())?)
    }

    /// Send every request of `blocks` and hold each answer to what is shown.
    fn session(&self, blocks: Vec<Block>) -> Outcome {
        let mut given = Given::default();
        let mut blocks = blocks.into_iter();
        let mut ran = 0;
        while let Some(asked) = blocks.next() {
            let line = asked.line;
            let shown = blocks.next();
            let shown = shown.ok_or_else(|| at_line(line, "no answer is shown"))?;
            let request = given.filled(&asked.held)?.write();
            let request = request.ok_or("the request cannot be written")?;
            let answer = match (asked.kind.as_str(), shown.kind.as_str()) {
                ("request", "answer") => {
                    let (code, answer) = self.api(&asked.flags, &request)?;
                    let outcome = answer.get("outcome").and_then(Json::text);
                    let expected = i32::from(outcome != Some("done"));
                    assert_eq!(code, Some(expected), "line {line}: exit code");
                    given.keep(&answer);
                    answer
                }
                ("mcp", "mcp-answer") => self.mcp(&asked.flags, &request)?,
                _ => return Err(at_line(line, "not a request and its answer").into()),
            };
            if let Some(why) = differs(&shown.held, &answer, "answer") {
                let said = answer.write().ok_or("the answer cannot be written")?;
                return Err(at_line(shown.line, &[&why, "\n", &said].concat()).into());
            }
            ran += 1;
        }
        assert!(ran > 0, "the document has no example");
        Ok(())
    }
}

#[test]
fn every_example_of_the_document_is_what_the_program_answers() -> Outcome {
    desk()?.session(blocks(false)?)
}

/// With the real engine, Cargo and the export templates: run by name, it takes
/// minutes.
#[test]
#[ignore = "builds the game library with the engine"]
fn every_example_that_builds_is_what_the_program_answers() -> Outcome {
    let desk = building_desk()?;
    desk.session(blocks(true)?)?;
    let game = desk.root.join("game");
    assert!(game.join("frameworks_generated").is_dir());
    assert!(game.join("build").join("game.exe").is_file());
    assert!(game.join("lobby.tscn").is_file() && !game.join("hall.tscn").exists());
    Ok(())
}
