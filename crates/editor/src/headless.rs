//! The editor without a window: compiling a project and exporting its game
//! from a command line. It asks nothing; what needs an answer is an error.

use crate::studio::{self, Consent, Making};
use builder::Profile;
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const USAGE: &str = "editor compile --project DIR --godot EXE --profile debug|release [--trust] [--accept-changes]
editor export  --project DIR --godot EXE --profile debug|release --preset NAME --output FILE [--replace] [--trust] [--accept-changes]
editor mcp     --project DIR [the permission flags of editor api]

editor [PROJECT.fwks]

`editor compile` builds the game library and installs it in the project, as Build
does. The `compile` verb of `editor api` and of `editor mcp` only checks the
documents and writes nothing.

Without arguments, or with the file of one project, the editor opens. Building
runs the engine and code of the project, so it has to be a project that was
allowed to run in the editor, or --trust has to say so. Scenes that use
something a new library calls another way are only changed with
--accept-changes; what they said before is kept.

";

pub(crate) const STRANGER: &str = "This project has not been allowed to run. Allow it in the editor, or pass --trust if you know where it comes from.";

#[derive(Debug, Default, Eq, PartialEq)]
pub(crate) struct Asked {
    pub(crate) export: bool,
    pub(crate) project: Option<PathBuf>,
    pub(crate) godot: Option<PathBuf>,
    pub(crate) profile: Option<Profile>,
    pub(crate) preset: Option<String>,
    pub(crate) output: Option<PathBuf>,
    pub(crate) replace: bool,
    pub(crate) trust: bool,
    pub(crate) accept_changes: bool,
}

fn wrong(parts: &[&str]) -> String {
    let mut text = parts.concat();
    text.push_str("\n\n");
    text.push_str(USAGE);
    text.push_str(crate::api::USAGE);
    text
}

/// The text of an argument that is compared or kept as text. A path is not.
fn text<'word>(word: &'word OsStr, named: &str) -> Result<&'word str, String> {
    word.to_str()
        .ok_or_else(|| wrong(&[named, " is not readable text"]))
}

/// What the arguments of a command ask for.
fn read(words: Vec<OsString>) -> Result<Asked, String> {
    let mut words = words.into_iter();
    let command = words
        .next()
        .ok_or_else(|| wrong(&["A command is missing"]))?;
    let export = match text(&command, "The command")? {
        "compile" => false,
        "export" => true,
        other => return Err(wrong(&["Unknown command: ", other])),
    };
    let mut asked = Asked {
        export,
        ..Asked::default()
    };
    let mut given = Vec::new();
    while let Some(word) = words.next() {
        let word = text(&word, "An argument")?.to_owned();
        if given.contains(&word) {
            return Err(wrong(&[&word, " is given twice"]));
        }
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
                    "--preset" if export => {
                        let name = text(&value, "The value of --preset")?;
                        asked.preset = Some(name.to_owned());
                    }
                    "--output" if export => asked.output = Some(value.into()),
                    "--profile" => {
                        asked.profile = Some(match text(&value, "The value of --profile")? {
                            "debug" => Profile::Debug,
                            "release" => Profile::Release,
                            other => return Err(wrong(&["Unknown profile: ", other])),
                        });
                    }
                    _ => return Err(wrong(&["Unknown argument: ", &word])),
                }
            }
        }
        given.push(word);
    }
    Ok(asked)
}

fn absolute(path: Option<PathBuf>, name: &str) -> Result<PathBuf, String> {
    let path = path.ok_or_else(|| wrong(&[name, " is missing"]))?;
    std::path::absolute(path).map_err(|error| error.to_string())
}

/// What the command admits to be built. `preferences` is where grants are kept.
pub(crate) fn making(asked: &Asked, preferences: Option<PathBuf>) -> Result<Making, String> {
    let project = absolute(asked.project.clone(), "--project")?;
    let engine = absolute(asked.godot.clone(), "--godot")?;
    let profile = asked
        .profile
        .ok_or_else(|| wrong(&["--profile is missing"]))?;
    if !engine.is_file() {
        return Err(String::from("--godot does not name a file"));
    }
    // --trust is of this invocation alone, so there is nothing to ask again. A
    // stored grant can be taken back while the build runs.
    let warrant = if asked.trust {
        None
    } else {
        Some(studio::granted(preferences, &project).ok_or(STRANGER)?)
    };
    let state = crate::storage::draft::directory();
    let state = state.and_then(|held| held.parent().map(PathBuf::from));
    Ok(Making {
        state: state.ok_or("There is no state folder to build in")?,
        project,
        engine,
        profile,
        consent: if asked.accept_changes {
            Consent::Any
        } else {
            Consent::Unasked
        },
        warrant,
    })
}

fn work(asked: Asked) -> Result<Vec<String>, String> {
    let making = making(&asked, crate::storage::preferences::file())?;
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
    let wanted = (preset.as_str(), output.as_path(), asked.replace);
    let (made, receipt) = making.export(wanted, &|| Ok(()), &cancel)?;
    let mut lines = made.notes;
    lines.push(studio::exported(&receipt));
    Ok(lines)
}

fn say(mut out: impl io::Write, text: &str) -> io::Result<()> {
    out.write_all(text.as_bytes())?;
    out.write_all(b"\n")?;
    out.flush()
}

/// Do what the command `words` asks, and say how it went.
pub fn run(words: Vec<OsString>) -> ExitCode {
    let done = read(words).and_then(work);
    let told = match &done {
        Ok(lines) => say(io::stdout(), &lines.join("\n")),
        Err(why) => say(io::stderr(), why),
    };
    if done.is_ok() && told.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::{Asked, STRANGER, making, read, work};
    use builder::Profile;
    use std::ffi::OsString;
    use std::sync::Arc;

    fn words(text: &str) -> Vec<OsString> {
        text.split(' ').map(OsString::from).collect()
    }

    #[test]
    fn a_project_nobody_allowed_is_refused_unless_this_run_trusts_it()
    -> Result<(), Box<dyn std::error::Error>> {
        let scratch = crate::storage::tests::Scratch::new()?;
        let project = scratch.path().to_path_buf();
        std::fs::write(scratch.file("project.godot"), "config_version=5\n")?;
        let engine = scratch.file("engine.cmd");
        std::fs::write(&engine, "@exit /b 1\r\n")?;
        let asked = |trust| Asked {
            project: Some(project.clone()),
            godot: Some(engine.clone()),
            profile: Some(Profile::Debug),
            trust,
            ..Asked::default()
        };
        let preferences = || crate::storage::preferences::file().map(std::fs::read);
        let before = preferences().and_then(Result::ok);
        assert_eq!(work(asked(false)), Err(String::from(STRANGER)));
        // Without documents there is nothing to build, so no engine is started.
        let done = work(asked(true))?;
        assert_eq!(done, ["The project has no documents"]);
        // The flag is of this process: nothing was written and nothing allowed.
        assert_eq!(preferences().and_then(Result::ok), before);
        assert!(crate::studio::granted(crate::storage::preferences::file(), &project).is_none());
        assert_eq!(work(asked(false)), Err(String::from(STRANGER)));
        Ok(())
    }

    #[test]
    fn a_grant_taken_back_after_admission_stops_the_build_before_it_runs_anything()
    -> Result<(), Box<dyn std::error::Error>> {
        let scratch = crate::storage::tests::Scratch::new()?;
        let project = scratch.path().to_path_buf();
        std::fs::write(scratch.file("project.godot"), "config_version=5\n")?;
        std::fs::write(scratch.file("held.fwdoc"), "not read before the grant")?;
        let engine = scratch.file("engine.cmd");
        std::fs::write(&engine, "@exit /b 1\r\n")?;
        let preferences = scratch.file("preferences.txt");
        let root = std::fs::canonicalize(&project)?;
        let root = root.to_str().ok_or("not text")?;
        let granted = ["frameworks-preferences 1\ntrusted ", root, "\n"].concat();
        std::fs::write(&preferences, &granted)?;
        let asked = Asked {
            project: Some(project.clone()),
            godot: Some(engine),
            profile: Some(Profile::Debug),
            ..Asked::default()
        };
        let mut admitted = making(&asked, Some(preferences.clone()))?;
        admitted.state = scratch.file("state");
        std::fs::write(&preferences, "frameworks-preferences 1\n")?;
        let refused = |held: &crate::studio::Making| {
            let why = held.run(&Arc::default()).err();
            why.is_some_and(|why| why.starts_with("Safe Mode"))
        };
        assert!(refused(&admitted));
        assert!(!admitted.state.exists());
        // With the grant in force the build goes on, to the engine that fails.
        std::fs::write(&preferences, &granted)?;
        let mut admitted = making(&asked, Some(preferences.clone()))?;
        admitted.state = scratch.file("state");
        assert!(!refused(&admitted));
        Ok(())
    }

    #[test]
    fn arguments_say_what_to_do_or_why_they_do_not() {
        // The usage lists the interface too, as that states it.
        let why = read(Vec::new()).err();
        assert!(why.is_some_and(|why| why.contains(crate::api::USAGE)));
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
        assert_eq!(read(words(text)), Ok(asked));
        for wrong in [
            "open",
            "compile --project",
            "compile --profile fast",
            "compile --output o.exe",
            "export --what is",
            "compile surplus",
            "compile --project a extra",
            "compile --project a --project b",
            "compile --trust --trust",
        ] {
            assert!(read(words(wrong)).is_err(), "{wrong}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_path_is_kept_whole_and_other_values_must_be_text() {
        use std::os::windows::ffi::OsStringExt as _;
        // An unpaired surrogate: a name Windows allows and text cannot hold.
        let odd = OsString::from_wide(&[0xD800]);
        let mut project = words("compile --project");
        project.push(odd.clone());
        let asked = read(project).map(|asked| asked.project);
        assert_eq!(asked, Ok(Some(odd.clone().into())));
        for before in ["compile --profile", "export --preset", "compile"] {
            let mut line = words(before);
            line.push(odd.clone());
            let why = read(line).err();
            assert!(
                why.is_some_and(|why| why.contains("not readable text")),
                "{before}"
            );
        }
    }
}
