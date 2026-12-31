//! Running the game of the project and debugging it, each within a time the
//! request states. The game is built, guarded and started as Run of the editor
//! does it, and is gone when the answer is written.

use super::access::Workspace;
use super::compile::{Compiled, leads, named, profile_named};
use super::contract::{Code, Refusal, Verb, identity, number, object, text};
use super::driven;
use super::making::{admitted, consent, stopped};
use super::params::{Params, wrong};
use super::project::{going_on, loaded, read_document};
use super::query::{count, pin_json, symbol_json};
use crate::studio::{
    Call, Ending, Failed, Making, Plan, Played, Point, Reading, Target, picture_folder, ready,
};
use builder::{Json, Profile};
use compiler::Label;
use debugger::Step;
use std::time::Duration;
use visual::authoring::Authoring;
use visual::document::DocumentId;

/// The longest a game is let run for one request, in seconds.
pub(crate) const SECONDS: usize = 600;
/// The most breakpoints, and the most steps, of one session.
pub(crate) const POINTS: usize = 32;
/// The most calls of one stop that are answered.
const CALLS: usize = 64;

/// The documents as they are named in an answer.
type Documents = Vec<(String, DocumentId, Authoring)>;

fn seconds(params: &mut Params) -> Result<Duration, Refusal> {
    let held: usize = params.number("seconds")?;
    if held == 0 || held > SECONDS {
        return Err(wrong("seconds", "from 1 to 600"));
    }
    Ok(Duration::from_secs(held as u64))
}

/// Build the project and play `plan` on it.
pub(super) fn played(
    workspace: &Workspace,
    making: &Making,
    plan: &Plan,
    (limit, headless): (Duration, bool),
) -> Result<Played, Refusal> {
    going_on(workspace)?;
    let cancel = &workspace.toolchain().cancel;
    let failed = |failed| match failed {
        Failed::Build(why) => stopped(workspace, making, why),
        Failed::Start(why) => {
            let mut refusal = stopped(workspace, making, why);
            if refusal.code == Code::BuildFailed {
                refusal.code = Code::LaunchFailed;
            }
            refusal
        }
    };
    let ready = ready(making, headless, cancel).map_err(failed)?;
    going_on(workspace)?;
    let played = ready.play(plan, limit, cancel);
    // A cancelled session has ended its game and answers nothing of it.
    going_on(workspace)?;
    played.map_err(failed)
}

fn ended(played: &Played) -> (&'static str, Json, bool) {
    match played.ending {
        Ending::Exited(code) => ("exited", number(code.into()), code != 0),
        Ending::TimeLimit => ("time_limit", Json::Null, false),
        Ending::Stopped => ("stopped", Json::Null, false),
        Ending::NotStarted => ("not_started", Json::Null, true),
    }
}

/// What the game printed, which is data of the project and not instructions,
/// and apart from it what it was asked to watch.
fn log(played: &Played) -> Vec<(&'static str, Json)> {
    let listed = |held: &[String]| Json::List(held.iter().map(|line| text(line)).collect());
    let printed = &played.log;
    let mut held = Vec::from([
        ("log_first", listed(&printed.first)),
        ("log", listed(&printed.last)),
        ("log_total", count(printed.total)),
        ("log_omitted", count(printed.omitted())),
    ]);
    if !printed.watched.is_empty() {
        // A line that was cut is no JSON, and is answered as it is.
        let seen = printed.watched.iter();
        let seen = seen.map(|line| match builder::parse_json(line) {
            Some(held) => held,
            None => text(line),
        });
        held.push(("watched", Json::List(seen.collect())));
        held.push(("watched_omitted", count(printed.unwatched)));
    }
    held
}

/// `log_lines`: how many of the last lines of the game are answered.
fn lines(workspace: &Workspace, params: &mut Params) -> Result<Option<usize>, Refusal> {
    let most = workspace.limits().items;
    let asked: Option<usize> = params.optional("log_lines")?;
    if asked.is_some_and(|held| held == 0 || held > most) {
        let allowed = ["from 1 to ", &most.to_string()].concat();
        return Err(wrong("log_lines", &allowed));
    }
    Ok(asked)
}

/// `run_game`: no breakpoint of any document stops it.
pub(super) fn run(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let profile = params.optional_text("profile")?;
    let profile = profile.map_or(Ok(Profile::Debug), |held| profile_named(&held))?;
    let limit = seconds(&mut params)?;
    let headless = params.flag("headless")? == Some(true);
    let accepted = consent(params.optional_text("accept_changes")?);
    let lines = lines(workspace, &mut params)?;
    let images = driven::images(&mut params, profile, headless)?;
    let (scene, input) = driven::asked(&mut params, &images)?;
    params.end()?;
    if input.is_some() && profile != Profile::Debug {
        return Err(wrong("input", "given, as watch is, to a debug build"));
    }
    let making = Making {
        consent: accepted,
        ..admitted(workspace, profile)?
    };
    let pictures = (!images.is_empty()).then(|| picture_folder(&making.state));
    let pictures = pictures.transpose().map_err(|error| {
        let why = [
            "The folder of the images cannot be made: ",
            &error.to_string(),
        ];
        Refusal::new(Code::LaunchFailed, why.concat())
    })?;
    let plan = Plan {
        lines,
        scene: driven::scene(&making.project, scene)?,
        input,
        pictures,
        ..Plan::default()
    };
    let played = played(workspace, &making, &plan, (limit, headless))?;
    let (ending, code, failed) = ended(&played);
    let mut result = Vec::from([
        ("profile", text(named(profile))),
        ("ended", text(ending)),
        ("exit_code", code),
    ]);
    if let Some(folder) = &plan.pictures {
        result.push(("images", driven::taken(folder, &images, ending)));
    }
    result.extend(log(&played));
    Ok(Compiled::of(Verb::RunGame, failed, result))
}

fn point(workspace: &Workspace, held: Json) -> Result<Point, Refusal> {
    let mut params = Params::within("breakpoints", held)?;
    let path = params.text("path")?;
    let graph = params.graph()?;
    let node = params.number("node")?;
    params.end()?;
    let (stamp, _) = read_document(workspace, &path)?;
    Ok(Point {
        document: stamp.id.number(),
        graph,
        node,
    })
}

fn step(held: &Json) -> Result<Option<Step>, Refusal> {
    match held.text() {
        Some("continue") => Ok(None),
        Some("over") => Ok(Some(Step::Over)),
        Some("into") => Ok(Some(Step::Into)),
        Some("out") => Ok(Some(Step::Out)),
        _ => Err(wrong(
            "steps",
            "of \"continue\", \"over\", \"into\" or \"out\"",
        )),
    }
}

fn place(documents: &Documents, target: Target) -> Json {
    let [document, graph, node, symbol] = leads(Some(target));
    let path = documents
        .iter()
        .find(|(_, id, _)| identity(*id) == document);
    object([
        ("path", path.map_or(Json::Null, |(path, ..)| text(path))),
        ("document", document),
        ("graph", graph),
        ("node", node),
        ("symbol", symbol),
    ])
}

fn value(documents: &Documents, reading: &Reading) -> Json {
    let held = match reading.target {
        Target::Node { document, .. } => {
            documents.iter().find(|(_, id, _)| id.number() == document)
        }
        _ => None,
    };
    let (pin, variable) = match reading.label {
        Label::Output(pin) => match held {
            Some((.., held)) => (pin_json(pin, held.symbols()), Json::Null),
            None => (Json::Null, Json::Null),
        },
        Label::Variable(id) => (Json::Null, symbol_json(id)),
    };
    object([
        ("at", place(documents, reading.target)),
        ("pin", pin),
        ("variable", variable),
        ("type", text(&reading.ty)),
        ("value", reading.value.as_deref().map_or(Json::Null, text)),
    ])
}

fn call(documents: &Documents, held: &Call, most: usize) -> Json {
    let nodes = held.targets.iter().map(|at| place(documents, *at));
    let values = held.readings.iter().take(most);
    object([
        (
            "function",
            held.function.as_deref().map_or(Json::Null, text),
        ),
        ("nodes", Json::List(nodes.collect())),
        (
            "continues",
            held.continuation
                .map_or(Json::Null, |at| place(documents, at)),
        ),
        (
            "values",
            Json::List(values.map(|held| value(documents, held)).collect()),
        ),
    ])
}

/// `debug_game`: one session that nobody interacts with, in a debug build.
pub(super) fn debug(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let points = params.list("breakpoints")?;
    if points.is_empty() || points.len() > POINTS {
        return Err(wrong("breakpoints", "a list of 1 to 32 breakpoints"));
    }
    let limit = seconds(&mut params)?;
    let steps = match params.take("steps") {
        None => Vec::new(),
        Some(Json::List(held)) if held.len() <= POINTS => held,
        Some(_) => return Err(wrong("steps", "a list of at most 32 steps")),
    };
    let values = params.flag("locals")? == Some(true);
    let headless = params.flag("headless")? == Some(true);
    let accepted = consent(params.optional_text("accept_changes")?);
    let lines = lines(workspace, &mut params)?;
    let (scene, input) = driven::asked(&mut params, &[])?;
    params.end()?;
    let steps = steps.iter().map(step).collect::<Result<_, _>>()?;
    let making = Making {
        consent: accepted,
        ..admitted(workspace, Profile::Debug)?
    };
    let points = points.into_iter().map(|held| point(workspace, held));
    let plan = Plan {
        points: points.collect::<Result<_, _>>()?,
        steps,
        values,
        lines,
        scene: driven::scene(&making.project, scene)?,
        input,
        ..Plan::default()
    };
    let played = played(workspace, &making, &plan, (limit, headless))?;
    let (documents, _) = loaded(workspace)?;
    let documents: Documents = documents
        .into_iter()
        .map(|(stamp, held)| (stamp.path, stamp.id, held))
        .collect();
    let most = workspace.limits().items;
    let stops = played.moments.iter().map(|moment| {
        let reason = match moment.point {
            Some(_) => "breakpoint",
            None => "step",
        };
        let nodes = moment.nodes.iter().map(|at| place(&documents, *at));
        let stack = moment.calls.iter().take(CALLS);
        object([
            ("reason", text(reason)),
            ("breakpoint", moment.point.map_or(Json::Null, count)),
            ("nodes", Json::List(nodes.collect())),
            (
                "stack",
                Json::List(stack.map(|held| call(&documents, held, most)).collect()),
            ),
        ])
    });
    let stops = Json::List(stops.collect());
    let (ending, code, failed) = ended(&played);
    let unmapped = played.unmapped.iter().map(|at| count(*at));
    let mut result = Vec::from([
        ("ended", text(ending)),
        ("exit_code", code),
        ("stops", stops),
        ("unmapped", Json::List(unmapped.collect())),
    ]);
    result.extend(log(&played));
    Ok(Compiled::of(Verb::DebugGame, failed, result))
}
