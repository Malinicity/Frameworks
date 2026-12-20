//! The editor without a window: compiling a project and exporting its game
//! from a command line. It asks nothing; what needs an answer is an error.

use crate::studio::{self, Making};
use builder::Profile;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const USAGE: &str = "editor compile --project DIR --godot EXE --profile debug|release [--trust] [--accept-changes]
editor export  --project DIR --godot EXE --profile debug|release --preset NAME --output FILE [--replace] [--trust] [--accept-changes]

Without arguments the editor opens. Building runs the engine and code of the
project, so it has to be a project that was allowed to run in the editor, or
--trust has to say so. Scenes that use something a new library calls another
way are only changed with --accept-changes; what they said before is kept.
";

const STRANGER: &str = "This project has not been allowed to run. Allow it in the editor, or pass --trust if you know where it comes from.";

#[derive(Debug, Default, Eq, PartialEq)]
struct Asked {
    export: bool,
    project: Option<PathBuf>,
    godot: Option<PathBuf>,
    profile: Option<Profile>,
    preset: Option<String>,
    output: Option<PathBuf>,
    replace: bool,
    trust: bool,
    accept_changes: bool,
}

fn wrong(parts: &[&str]) -> String {
    let mut text = parts.concat();
    text.push_str("\n\n");
    text.push_str(USAGE);
    text
}

/// What the arguments ask for; nothing when there are none.
fn read(words: Vec<String>) -> Result<Option<Asked>, String> {
    let mut words = words.into_iter();
    let Some(command) = words.next() else {
        return Ok(None);
    };
    let export = match command.as_str() {
        "compile" => false,
        "export" => true,
        _ => return Err(wrong(&["Unknown command: ", &command])),
    };
    let mut asked = Asked {
        export,
        ..Asked::default()
    };
    while let Some(word) = words.next() {
        match word.as_str() {
            "--trust" => asked.trust = true,
            "--accept-changes" => asked.accept_changes = true,
            "--replace" if export => asked.replace = true,
            _ => {
                let Some(value) = words.next() else {
                    return Err(wrong(&[&word, " is unknown or needs a value"]));
                };
                match word.as_str() {
                    "--project" => asked.project = Some(value.into()),
                    "--godot" => asked.godot = Some(value.into()),
                    "--preset" if export => asked.preset = Some(value),
                    "--output" if export => asked.output = Some(value.into()),
                    "--profile" => {
                        asked.profile = Some(match value.as_str() {
                            "debug" => Profile::Debug,
                            "release" => Profile::Release,
                            _ => return Err(wrong(&["Unknown profile: ", &value])),
                        });
                    }
                    _ => return Err(wrong(&["Unknown argument: ", &word])),
                }
            }
        }
    }
    Ok(Some(asked))
}

fn absolute(path: Option<PathBuf>, name: &str) -> Result<PathBuf, String> {
    let path = path.ok_or_else(|| wrong(&[name, " is missing"]))?;
    std::path::absolute(path).map_err(|error| error.to_string())
}

fn work(asked: Asked) -> Result<Vec<String>, String> {
    let project = absolute(asked.project, "--project")?;
    let engine = absolute(asked.godot, "--godot")?;
    let profile = asked
        .profile
        .ok_or_else(|| wrong(&["--profile is missing"]))?;
    if !engine.is_file() {
        return Err(String::from("--godot does not name a file"));
    }
    if !asked.trust && !studio::may_run(&project) {
        return Err(String::from(STRANGER));
    }
    let state = crate::storage::draft::directory();
    let state = state.and_then(|held| held.parent().map(PathBuf::from));
    let making = Making {
        state: state.ok_or("There is no state folder to build in")?,
        project,
        engine,
        profile,
        accept_changes: asked.accept_changes,
    };
    let cancel = Arc::new(AtomicBool::new(false));
    if !asked.export {
        let made = making.run(&cancel)?;
        let mut lines = made.notes;
        lines.extend(made.generation.map(|held| {
            let number = held.number().to_string();
            ["The project has generation ", &number].concat()
        }));
        return Ok(lines);
    }
    let output = absolute(asked.output, "--output")?;
    let preset = asked
        .preset
        .ok_or_else(|| wrong(&["--preset is missing"]))?;
    let (made, receipt) = making.export((&preset, &output, asked.replace), &cancel)?;
    let mut lines = made.notes;
    lines.push(studio::exported(&receipt));
    Ok(lines)
}

fn say(mut out: impl io::Write, text: &str) -> io::Result<()> {
    out.write_all(text.as_bytes())?;
    out.write_all(b"\n")?;
    out.flush()
}

/// Do what the arguments of the program ask, if there are any.
pub fn run() -> Option<ExitCode> {
    let words = std::env::args_os().skip(1);
    let words = words.map(|word| word.to_string_lossy().into_owned());
    let done = match read(words.collect()) {
        Ok(None) => return None,
        Ok(Some(asked)) => work(asked),
        Err(why) => Err(why),
    };
    let told = match &done {
        Ok(lines) => say(io::stdout(), &lines.join("\n")),
        Err(why) => say(io::stderr(), why),
    };
    Some(if done.is_ok() && told.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::{Asked, read};
    use builder::Profile;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn arguments_say_what_to_do_or_why_they_do_not() {
        assert_eq!(read(Vec::new()), Ok(None));
        let text = "export --project a --godot g.exe --profile release --preset Win --output o.exe --trust --accept-changes";
        let asked = Asked {
            export: true,
            project: Some("a".into()),
            godot: Some("g.exe".into()),
            profile: Some(Profile::Release),
            preset: Some("Win".into()),
            output: Some("o.exe".into()),
            replace: false,
            trust: true,
            accept_changes: true,
        };
        assert_eq!(read(words(text)), Ok(Some(asked)));
        for wrong in [
            "open",
            "compile --project",
            "compile --profile fast",
            "compile --output o.exe",
            "export --what is",
        ] {
            assert!(read(words(wrong)).is_err(), "{wrong}");
        }
    }
}
