//! Playing the playtests the tests of a project declare: a `#[test]` of its
//! handwritten modules says by `builder::playtest` the `input` steps of
//! `run_game` with what the game is expected to show, print and animate between
//! them, and `run_tests` plays them without a window. The real game is driven
//! and watched as `run_game` does it.

use super::access::Workspace;
use super::contract::{Code, Refusal, number, object, text};
use super::driven;
use super::params::{Params, wrong};
use super::play::{SECONDS, played};
use crate::studio::{Ending, Making, Plan, Played, UserData};
use builder::playtest::MARK;
use builder::{Json, parse_json};
use std::collections::BTreeSet;
use std::time::Duration;

/// How long the game runs beyond its last step or wait when the test does not say.
const AFTER: u64 = 3;
/// How much of the end of the game's log a failed playtest answers.
const LINES: usize = 20;
/// What the game prints once it was given every step.
const APPLIED: &str = "[input] every step was applied";

/// A playtest that a test declared.
pub(super) struct Declared {
    /// The test, as the harness names it.
    pub(super) test: String,
    held: Option<Json>,
}

/// The step that failed, none when the whole run did, and why.
type Failure = (Option<usize>, String);

pub(super) struct Outcome {
    name: String,
    failure: Option<Failure>,
    log: Vec<String>,
}

enum Expected {
    Printed(String),
    Control {
        at: u64,
        path: String,
        visible: bool,
    },
    /// The `clip` of a player or a `state` of a tree.
    Plays {
        at: u64,
        player: String,
        of: &'static str,
        wanted: String,
    },
}

struct Playtest {
    scene: Option<String>,
    seconds: u64,
    input: Option<String>,
    expected: Vec<(usize, Expected)>,
}

/// The playtests the tests declared, from what their run said, in the order of
/// their names.
pub(super) fn declared(said: &str) -> Vec<Declared> {
    let lines = said.lines().filter_map(|line| line.strip_prefix(MARK));
    let mut found: Vec<Declared> = lines
        .map(|line| {
            let held = parse_json(line);
            let test = held.as_ref().and_then(|held| held.get("test"));
            let test = test.and_then(Json::text);
            let test = test.map_or_else(|| "playtest".to_owned(), str::to_owned);
            Declared { test, held }
        })
        .collect();
    found.sort_by(|one, other| one.test.cmp(&other.test));
    found
}

/// A step that expects something: what it expects and, when timed, when.
fn expected(step: Json) -> Result<Expected, Refusal> {
    const SHAPE: &str = "of expect_log, expect_control, expect_hidden, expect_clip or \
        expect_state, beside those of run_game's input";
    let mut params = Params::within("steps", step)?;
    if let Some(printed) = params.optional_text("log")? {
        params.end()?;
        return Ok(Expected::Printed(printed));
    }
    let at = u64::from(params.number::<u32>("at")?);
    let control = params.optional_text("control")?;
    let player = params.optional_text("player")?;
    let visible = params.flag("visible")?;
    let clip = params.optional_text("clip")?;
    let state = params.optional_text("state")?;
    params.end()?;
    let plays = |player, of, wanted| Expected::Plays {
        at,
        player,
        of,
        wanted,
    };
    match (control, player, visible, clip, state) {
        (Some(path), None, visible, None, None) => Ok(Expected::Control {
            at,
            path,
            visible: visible != Some(false),
        }),
        (None, Some(player), None, Some(clip), None) => Ok(plays(player, "clip", clip)),
        (None, Some(player), None, None, Some(state)) => Ok(plays(player, "state", state)),
        _ => Err(wrong("steps", SHAPE)),
    }
}

/// The `watch` that lets what is expected be seen, each dump once.
fn watches(expected: &[(usize, Expected)]) -> Vec<Json> {
    let asked: BTreeSet<(u64, Option<&str>)> = expected
        .iter()
        .filter_map(|(_, held)| match held {
            Expected::Printed(_) => None,
            Expected::Control { at, .. } => Some((*at, None)),
            Expected::Plays { at, player, .. } => Some((*at, Some(player.as_str()))),
        })
        .collect();
    let watch = |(at, player): (u64, Option<&str>)| {
        let seen = match player {
            None => ("controls", Json::Bool(true)),
            Some(player) => ("players", Json::List(Vec::from([text(player)]))),
        };
        object([("at", number(at)), seen])
    };
    asked.into_iter().map(watch).collect()
}

fn parsed(held: Json) -> Result<Playtest, Refusal> {
    let mut params = Params::within("playtest", held)?;
    params.optional_text("test")?;
    let scene = params.optional_text("scene")?;
    let seconds: Option<u32> = params.optional("seconds")?;
    let waited: Option<u32> = params.optional("waited")?;
    let steps = params.list("steps")?;
    params.end()?;
    let (mut pressed, mut wanted) = (Vec::new(), Vec::new());
    for (index, step) in steps.into_iter().enumerate() {
        if step.get("action").is_some() || step.get("x").is_some() {
            pressed.push(step);
        } else {
            wanted.push((index + 1, expected(step)?));
        }
    }
    let input = driven::input(pressed, watches(&wanted), &[])?;
    // The steps of the argument are in the order of their times.
    let last = input.as_deref().and_then(|held| {
        let step = held.rsplit(['=', ';']).next()?;
        step.split(':').next()?.parse::<u64>().ok()
    });
    let waited = waited.map_or(0, u64::from);
    let reached = last.map_or(waited, |held| held.max(waited)) / 1000 + AFTER;
    let seconds = seconds.map_or(reached, u64::from);
    if seconds == 0 || seconds > SECONDS as u64 {
        return Err(wrong("seconds", "from 1 to 600"));
    }
    Ok(Playtest {
        scene,
        seconds,
        input,
        expected: wanted,
    })
}

/// Whether `asked` is the end of `path`, in whole names, as the game reads it.
fn named(path: &str, asked: &str) -> bool {
    let before = path.strip_suffix(asked);
    before.is_some_and(|before| before.is_empty() || before.ends_with('/'))
}

/// What was watched of the first frame at or after `at` among the lines `of`
/// takes: the frame the step of that time was given in.
fn frame(watched: &[Json], at: u64, of: impl Fn(&Json) -> bool) -> Vec<&Json> {
    let when = |line: &Json| match line.get("at") {
        Some(Json::Number(held)) => held.parse::<u64>().ok(),
        _ => None,
    };
    let due = |line: &&Json| of(line) && when(line).is_some_and(|held| held >= at);
    let first = watched.iter().filter(due).filter_map(when).min();
    let lines = watched.iter().filter(due);
    lines.filter(|line| when(line) == first).collect()
}

fn met(expected: &Expected, watched: &[Json], log: &[&str]) -> Result<(), String> {
    let missed = |at: u64| ["the game did not reach ", &at.to_string(), " ms"].concat();
    let is =
        |line: &Json, key: &str, wanted: &str| line.get(key).and_then(Json::text) == Some(wanted);
    match expected {
        Expected::Printed(wanted) => {
            // The echo of an input is not something the game said.
            let said = log.iter().filter(|line| !line.starts_with("[input]"));
            let mut said = said.filter(|line| line.contains(wanted.as_str()));
            let missing = || ["the game did not print ", wanted].concat();
            said.next().map(|_| ()).ok_or_else(missing)
        }
        Expected::Control { at, path, visible } => {
            let dumped = |line: &Json| line.get("control").or(line.get("controls")).is_some();
            let seen = frame(watched, *at, dumped);
            if seen.is_empty() {
                return Err(missed(*at));
            }
            let shown = seen.iter().any(|line| {
                let held = line.get("control").and_then(Json::text);
                held.is_some_and(|held| named(held, path))
                    && line.get("visible") == Some(&Json::Bool(true))
            });
            match (shown, *visible) {
                (false, true) => Err(["no control ", path, " is visible"].concat()),
                (true, false) => Err(["the control ", path, " is visible"].concat()),
                _ => Ok(()),
            }
        }
        Expected::Plays {
            at,
            player,
            of,
            wanted,
        } => {
            let this = |line: &Json| {
                let held = line.get("player").and_then(Json::text);
                held.is_some_and(|held| named(held, player))
            };
            let seen = frame(watched, *at, this);
            let plays = seen.iter().any(|line| {
                let states = line.get("states").map_or(&[][..], Json::list);
                match *of {
                    "clip" => is(line, "clip", wanted),
                    _ => states.iter().any(|held| is(held, "state", wanted)),
                }
            });
            if plays {
                return Ok(());
            }
            let held = seen.first().and_then(|line| line.write());
            let held = held.ok_or_else(|| missed(*at))?;
            Err([player, " is not in ", of, " ", wanted, ": ", &held].concat())
        }
    }
}

/// Whether the run met the playtest. As in the test runner of an engine, an
/// error the game logs fails it.
fn judged(playtest: &Playtest, played: &Played) -> Result<(), Failure> {
    let printed = &played.log;
    let log: Vec<&str> = printed
        .first
        .iter()
        .chain(&printed.last)
        .map(String::as_str)
        .collect();
    let error = |line: &&&str| line.starts_with("ERROR:") || line.starts_with("SCRIPT ERROR:");
    if let Some(line) = log.iter().find(error) {
        return Err((None, ["the game logged an error: ", line].concat()));
    }
    match played.ending {
        Ending::Exited(code) if code != 0 => {
            let why = ["the game ended with exit code ", &code.to_string()].concat();
            return Err((None, why));
        }
        Ending::NotStarted => return Err((None, "the game did not start".into())),
        _ => {}
    }
    if playtest.input.is_some() && !log.contains(&APPLIED) {
        let left = log
            .iter()
            .rev()
            .find(|line| line.starts_with("[input] not"));
        let why = left.map_or("the game was not given every step", |line| *line);
        return Err((None, why.into()));
    }
    let watched: Vec<Json> = printed
        .watched
        .iter()
        .filter_map(|line| parse_json(line))
        .collect();
    for (step, expected) in &playtest.expected {
        met(expected, &watched, &log).map_err(|why| (Some(*step), why))?;
    }
    Ok(())
}

/// Play one. Steps that cannot be played fail as ones that the game misses.
pub(super) fn play(
    workspace: &Workspace,
    making: &Making,
    declared: Declared,
) -> Result<Outcome, Refusal> {
    let name = declared.test;
    let outcome = |name, failure, log| Outcome { name, failure, log };
    let unread = || Refusal::new(Code::Unreadable, "the steps of the playtest were not read");
    let held = declared.held.ok_or_else(unread).and_then(parsed);
    let held = held.and_then(|mut held| {
        let scene = driven::scene(&making.project, held.scene.take())?;
        Ok((held, scene))
    });
    let (playtest, scene) = match held {
        Ok(held) => held,
        Err(why) => return Ok(outcome(name, Some((None, why.message)), Vec::new())),
    };
    // Each playtest starts with no saves and leaves the player's alone.
    let data = UserData::new().map_err(|why| Refusal::new(Code::WriteFailed, why.to_string()))?;
    let plan = Plan {
        lines: Some(workspace.limits().items),
        scene,
        input: playtest.input.clone(),
        user_data: Some(data.dir().to_path_buf()),
        all_watched: true,
        ..Plan::default()
    };
    let limit = Duration::from_secs(playtest.seconds);
    let played = played(workspace, making, &plan, (limit, true))?;
    Ok(match judged(&playtest, &played) {
        Ok(()) => outcome(name, None, Vec::new()),
        Err(failure) => {
            let last = &played.log.last;
            let tail = last.get(last.len().saturating_sub(LINES)..);
            outcome(
                name,
                Some(failure),
                tail.map_or_else(Vec::new, <[String]>::to_vec),
            )
        }
    })
}

impl Outcome {
    /// What `failures` says of it, when it failed.
    pub(super) fn failure(&self) -> Option<String> {
        let (step, why) = self.failure.as_ref()?;
        let step = step.map_or_else(String::new, |step| {
            ["step ", &step.to_string(), ": "].concat()
        });
        Some([&self.name, ": ", &step, why].concat())
    }

    pub(super) fn json(&self) -> Json {
        let step = self.failure.as_ref().and_then(|(step, _)| *step);
        let why = self.failure.as_ref().map(|(_, why)| why.as_str());
        object([
            ("name", text(&self.name)),
            ("passed", Json::Bool(self.failure.is_none())),
            ("step", step.map_or(Json::Null, |held| number(held as u64))),
            ("why", why.map_or(Json::Null, text)),
            (
                "log",
                Json::List(self.log.iter().map(|line| text(line)).collect()),
            ),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use builder::playtest::Playtest as Written;

    fn read(written: &Written) -> Result<Playtest, String> {
        let mut found = declared(&written.line("modules::door::tests::opens"));
        let held = found.pop().and_then(|held| held.held).ok_or("not read")?;
        parsed(held).map_err(|why| why.message)
    }

    #[test]
    fn what_a_test_writes_is_read_as_the_steps_of_run_game_and_its_watch() -> Result<(), String> {
        let written = Written::new()
            .wait(500)
            .action("ui_accept")
            .wait(2000)
            .expect_hidden("Menu/Start")
            .expect_control("Hud")
            .expect_log("\"begun\"\n\\");
        let held = read(&written)?;
        let argument = "--frameworks-input=500:press:ui_accept;600:release:ui_accept;2500:controls";
        assert_eq!(held.input.as_deref(), Some(argument));
        assert_eq!(held.seconds, 2 + AFTER);
        let steps: Vec<usize> = held.expected.iter().map(|(step, _)| *step).collect();
        assert_eq!(steps, [2, 3, 4]);
        let said = held.expected.last().map(|(_, held)| held);
        assert!(matches!(said, Some(Expected::Printed(text)) if text == "\"begun\"\n\\"));
        // What is waited after the last step is run too.
        let waited = read(&Written::new().scene("res://a.tscn").wait(9000))?;
        assert_eq!((waited.seconds, waited.scene.is_some()), (9 + AFTER, true));
        assert!(read(&Written::new().seconds(0)).is_err());
        Ok(())
    }

    #[test]
    fn what_is_expected_is_read_from_the_frame_of_its_time() -> Result<(), String> {
        let watched: Vec<Json> = [
            r#"{"at":410,"control":"/root/A/Go","visible":true}"#,
            r#"{"at":910,"controls":0}"#,
            r#"{"at":910,"player":"/root/A/Anim","clip":"walk"}"#,
            r#"{"at":910,"player":"/root/A/Tree","states":[{"state":"run"}]}"#,
        ]
        .iter()
        .filter_map(|line| parse_json(line))
        .collect();
        let written = Written::new()
            .wait(400)
            .expect_control("A/Go")
            .expect_control("o")
            .wait(500)
            .expect_hidden("Go")
            .expect_clip("Anim", "walk")
            .expect_state("A/Tree", "run")
            .expect_clip("Anim", "idle")
            .wait(100)
            .expect_control("A/Go")
            .expect_log("pressed");
        let held = read(&written)?;
        let log = ["[input] 500 ms pressed"];
        let met: Vec<bool> = held
            .expected
            .iter()
            .map(|(_, expected)| met(expected, &watched, &log).is_ok())
            .collect();
        assert_eq!(met, [true, false, true, true, true, false, false, false]);
        Ok(())
    }
}
