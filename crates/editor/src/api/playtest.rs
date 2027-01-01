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
    /// The `value` a function of a node gives for `args`.
    Call {
        at: u64,
        node: String,
        method: String,
        args: String,
        value: String,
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
    const SHAPE: &str = "of expect_log, expect_control, expect_hidden, expect_clip, \
        expect_state or expect_call, beside those of run_game's input";
    let mut params = Params::within("steps", step)?;
    if let Some(printed) = params.optional_text("log")? {
        params.end()?;
        return Ok(Expected::Printed(printed));
    }
    let at = u64::from(params.number::<u32>("at")?);
    if let Some(node) = params.optional_text("call")? {
        let (method, args) = (params.text("method")?, params.text("args")?);
        let value = params.text("value")?;
        params.end()?;
        return Ok(Expected::Call {
            at,
            node,
            method,
            args,
            value,
        });
    }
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
            Expected::Printed(_) | Expected::Call { .. } => None,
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
    // A call may change what the next one finds, so they keep the order they were
    // written in. Those of one time share an entry, as many as an entry holds.
    let mut once = BTreeSet::new();
    let mut called: Vec<(u64, Vec<Json>)> = Vec::new();
    for (_, held) in expected {
        let Expected::Call {
            at,
            node,
            method,
            args,
            ..
        } = held
        else {
            continue;
        };
        if !once.insert((*at, node.as_str(), method.as_str(), args.as_str())) {
            continue;
        }
        let asked = object([
            ("node", text(node)),
            ("method", text(method)),
            ("args", text(args)),
        ]);
        match called.last_mut() {
            Some((time, calls)) if time == at && calls.len() < driven::STEPS => {
                calls.push(asked);
            }
            _ => called.push((*at, Vec::from([asked]))),
        }
    }
    let call = |(at, calls)| object([("at", number(at)), ("calls", Json::List(calls))]);
    let seen = asked.into_iter().map(watch);
    seen.chain(called.into_iter().map(call)).collect()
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
        Expected::Call {
            at,
            node,
            method,
            args,
            value,
        } => {
            let this = |line: &Json| {
                let held = line.get("call").and_then(Json::text);
                held.is_some_and(|held| named(held, node))
                    && is(line, "method", method)
                    && is(line, "args", args)
            };
            let seen = frame(watched, *at, this);
            if seen.iter().any(|line| is(line, "value", value)) {
                return Ok(());
            }
            let held = seen.first().and_then(|line| line.write());
            let held = held.ok_or_else(|| missed(*at))?;
            Err([
                node,
                ".",
                method,
                args,
                " did not give ",
                value,
                ": ",
                &held,
            ]
            .concat())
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
mod tests;
