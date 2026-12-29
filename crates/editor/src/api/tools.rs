//! The tools of the editor a project holds. Listing them compiles the project
//! in memory. Running one builds them and runs it on a copy, so that it only
//! says what it would change; `apply` writes that, and only that.

use super::access::{Permission, Workspace};
use super::compile::{Compiled, Program, content_hash, line, named, profile_named, program};
use super::contract::{Code, Refusal, Verb, members, number, object, text};
use super::making::{admitted, stopped};
use super::params::{Params, wrong};
use super::project::{going_on, whole};
use crate::studio::Making;
use builder::{Argument, Chosen, Json, Proposal, Replace, ReportRow, Row, SetRow, ToolError};
use compiler::{Fnv, Input, LeftOut, ParamKind, Tool, ToolParam};
use visual::authoring::Authoring;

const RESOURCES: &str = "res://";

/// The tools the documents hold, as the compiler offers them, and the functions it leaves out.
type Offered = (Program, Vec<Tool>, Vec<LeftOut>);

fn offered(workspace: &Workspace, held: &[Authoring]) -> Result<Offered, Refusal> {
    let program = if Input::tools(held).is_some() {
        program(workspace, held, true)?
    } else {
        Program {
            generated: None,
            refusals: Vec::new(),
            warnings: Vec::new(),
        }
    };
    let (tools, left_out) = match &program.generated {
        Some(generated) => (generated.offered.clone(), generated.left_out.clone()),
        None => Default::default(),
    };
    Ok((program, tools, left_out))
}

/// What a form begins with for `param`, which is what runs when nothing is said.
fn start(param: &ToolParam) -> &str {
    match (&param.kind, param.default.as_str()) {
        (ParamKind::Bool, "") => "false",
        (_, default) => default,
    }
}

fn param_json(param: &ToolParam) -> Json {
    let (sort, class, stored) = match &param.kind {
        ParamKind::Bool => ("bool", Json::Null, Json::Null),
        ParamKind::Int => ("int", Json::Null, Json::Null),
        ParamKind::Float => ("float", Json::Null, Json::Null),
        ParamKind::Text => ("text", Json::Null, Json::Null),
        ParamKind::Asset { class, stored } => ("resource", text(class), Json::Bool(*stored)),
    };
    object([
        ("name", text(&param.name)),
        ("type", text(sort)),
        ("class", class),
        ("stored", stored),
        ("default", text(start(param))),
    ])
}

pub(crate) fn list(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let window = params.window(workspace.limits().items)?;
    params.end()?;
    going_on(workspace)?;
    let held = whole(workspace)?;
    let (program, tools, left_out) = offered(workspace, &held)?;
    let compiles = program.refusals.is_empty();
    let (left_out, left_out_total) = rows(&left_out, workspace.limits().items, |held| {
        object([
            ("class", text(&held.class)),
            ("function", text(&held.function)),
            ("why", text(&held.why)),
        ])
    });
    let page = tools.iter().skip(window.offset).take(window.limit);
    let page: Vec<_> = page
        .map(|tool| {
            let params = tool.params.iter().map(param_json).collect();
            object([
                ("class", text(&tool.class)),
                ("function", text(&tool.function)),
                ("params", Json::List(params)),
            ])
        })
        .collect();
    let next = window.offset.saturating_add(page.len());
    let next = if next < tools.len() {
        number(next as u64)
    } else {
        Json::Null
    };
    let result = Vec::from([
        ("compiles", Json::Bool(compiles)),
        ("content_hash", content_hash(program.generated.as_ref())),
        ("refusals", Json::List(program.refusals)),
        ("warnings", Json::List(program.warnings)),
        ("total", number(tools.len() as u64)),
        ("offset", number(window.offset as u64)),
        ("next", next),
        ("tools", Json::List(page)),
        ("left_out", left_out),
        ("left_out_total", left_out_total),
    ]);
    Ok(Compiled::of(Verb::ListTools, !compiles, result))
}

/// What the request asks to run.
struct Order {
    class: String,
    function: String,
    arguments: Vec<(String, String)>,
    scene: Option<String>,
    nodes: Vec<String>,
    apply: bool,
    /// The proposal the caller saw, which is the one it asks to be written.
    seen: Option<String>,
}

fn words(name: &str, held: Vec<Json>) -> Result<Vec<String>, Refusal> {
    let held = held.into_iter().map(|held| match held {
        Json::Text(held) => Ok(held),
        _ => Err(wrong(name, "a list of texts")),
    });
    held.collect()
}

fn written(held: Option<Json>) -> Result<Vec<(String, String)>, Refusal> {
    let expected = || wrong("arguments", "an object of texts");
    let held = match held {
        None => Vec::new(),
        Some(held @ Json::Object(_)) => members(held)?,
        Some(_) => return Err(expected()),
    };
    let held = held.into_iter().map(|(name, held)| match held {
        Json::Text(held) => Ok((name, held)),
        _ => Err(expected()),
    });
    held.collect()
}

/// What the tool is given for each of its parameters, in their order.
fn arguments(
    workspace: &Workspace,
    tool: &Tool,
    given: &[(String, String)],
) -> Result<Vec<Argument>, Refusal> {
    let known = |name: &String| tool.params.iter().any(|param| param.name == *name);
    if let Some((name, _)) = given.iter().find(|(name, _)| !known(name)) {
        let why = ["The tool takes no parameter named ", name].concat();
        return Err(Refusal::new(Code::Malformed, why));
    }
    tool.params
        .iter()
        .map(|param| {
            let said = given.iter().find(|(name, _)| *name == param.name);
            let said = said.map_or_else(|| start(param), |(_, held)| held.as_str());
            let read = Argument::read(&param.kind, said).map_err(|why| {
                let why = [&param.name, " ", &why.to_string()].concat();
                Refusal::new(Code::Malformed, why)
            })?;
            if let Argument::Asset { path, .. } = &read {
                inside(workspace, path)?;
            }
            Ok(read)
        })
        .collect()
}

/// Refuse what is not a file of the project written as `res://…`.
pub(super) fn inside(workspace: &Workspace, path: &str) -> Result<(), Refusal> {
    let Some(relative) = path.strip_prefix(RESOURCES) else {
        let why = [path, " is not written as res://"].concat();
        return Err(Refusal::new(Code::OutsideProject, why));
    };
    workspace.locate(relative).map(drop)
}

/// What tells one proposal from another: what a person is shown of it, and what
/// the files it would replace hold and would hold.
pub(super) fn identity(proposal: &Proposal) -> String {
    let (sets, reports) = (&proposal.sets, &proposal.reports);
    let written = (&*proposal.moves, &*proposal.files);
    digest(&proposal.title, sets, reports, written)
}

pub(super) fn digest(
    title: &str,
    sets: &[SetRow],
    reports: &[ReportRow],
    (moves, files): (&[Row], &[Replace]),
) -> String {
    let mut sum = Fnv::new();
    let feed = |sum: &mut Fnv, words: &[&str]| {
        for word in words {
            sum.field(word.as_bytes());
        }
    };
    feed(&mut sum, &[title]);
    for row in sets {
        let held = [&row.file, &row.node, &row.property, &row.before, &row.after];
        feed(&mut sum, &["set"]);
        feed(&mut sum, &held.map(String::as_str));
    }
    for row in reports {
        let asset = row.asset.as_deref().map_or("", |asset| asset);
        let held = ["report", row.severity.word(), asset, &row.message];
        feed(&mut sum, &held);
    }
    for row in moves {
        let [size, held] = [row.size.to_string(), row.sum.to_string()];
        feed(&mut sum, &["move", &row.from, &row.to, &size, &held]);
    }
    for file in files {
        feed(&mut sum, &["file", &file.path]);
        sum.field(&file.before);
        sum.field(&file.after);
    }
    super::contract::hex(u128::from(sum.finish()), 16)
}

/// The first items of `rows`, as many as one answer holds, and how many there are.
fn rows<T>(rows: &[T], most: usize, row: impl Fn(&T) -> Json) -> (Json, Json) {
    let page = rows.iter().take(most).map(row).collect();
    (Json::List(page), number(rows.len() as u64))
}

pub(super) fn proposed(proposal: &Proposal, most: usize) -> Vec<(&'static str, Json)> {
    let (sets, sets_total) = rows(&proposal.sets, most, |row| {
        object([
            ("file", text(&row.file)),
            ("node", text(&row.node)),
            ("property", text(&row.property)),
            ("before", text(&row.before)),
            ("after", text(&row.after)),
        ])
    });
    let (files, files_total) = rows(&proposal.files, most, |file| {
        object([
            ("path", text(&file.path)),
            ("before", number(file.before.len() as u64)),
            ("after", number(file.after.len() as u64)),
        ])
    });
    let (moves, moves_total) = rows(&proposal.moves, most, |row| {
        object([("from", text(&row.from)), ("to", text(&row.to))])
    });
    let (reports, reports_total) = rows(&proposal.reports, most, |row| {
        let asset = row.asset.as_deref().map_or(Json::Null, text);
        object([
            ("severity", text(row.severity.word())),
            ("asset", asset),
            ("message", text(&row.message)),
        ])
    });
    Vec::from([
        ("title", text(&proposal.title)),
        ("sets", sets),
        ("sets_total", sets_total),
        ("files", files),
        ("files_total", files_total),
        ("moves", moves),
        ("moves_total", moves_total),
        ("reports", reports),
        ("reports_total", reports_total),
        ("proposal", Json::Text(identity(proposal))),
    ])
}

/// The nodes chosen in the scene the request names.
fn chosen(workspace: &Workspace, making: &Making, order: &Order) -> Result<Vec<Chosen>, Refusal> {
    let Some(scene) = &order.scene else {
        return Ok(Vec::new());
    };
    inside(workspace, scene)?;
    let held = making.tool_nodes(scene, &order.nodes);
    held.map_err(|why| Refusal::new(Code::NotFound, why))
}

pub(crate) fn run(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let class = params.text("class")?;
    let function = params.text("function")?;
    let arguments_given = written(params.take("arguments"))?;
    let scene = params.optional_text("scene")?;
    let nodes = match params.take("nodes") {
        None => Vec::new(),
        Some(Json::List(held)) => words("nodes", held)?,
        Some(_) => return Err(wrong("nodes", "a list of texts")),
    };
    let profile = params.optional_text("profile")?;
    let profile = profile_named(profile.as_deref().map_or("debug", |profile| profile))?;
    let order = Order {
        class,
        function,
        arguments: arguments_given,
        scene,
        nodes,
        apply: params.flag("apply")? == Some(true),
        seen: params.optional_text("proposal")?,
    };
    params.end()?;
    if order.scene.is_none() && !order.nodes.is_empty() {
        return Err(wrong("scene", "given with nodes"));
    }
    if order.apply {
        workspace.require(Permission::Edit)?;
        if order.seen.is_none() {
            let why = "apply takes the proposal that a preview answered";
            return Err(Refusal::new(Code::ConfirmationRequired, why));
        }
    }
    let making = admitted(workspace, profile)?;
    going_on(workspace)?;
    if order.apply {
        let ready = making.ready();
        ready.map_err(|why| Refusal::new(Code::RecoveryRequired, why))?;
    }
    ran(workspace, &making, &order)
}

fn ran(workspace: &Workspace, making: &Making, order: &Order) -> Result<Compiled, Refusal> {
    let held = whole(workspace)?;
    let (program, tools, left_out) = offered(workspace, &held)?;
    let mut result = Vec::from([
        ("profile", text(named(making.profile))),
        ("class", text(&order.class)),
        ("function", text(&order.function)),
        ("compiles", Json::Bool(program.refusals.is_empty())),
        ("content_hash", content_hash(program.generated.as_ref())),
        ("refusals", Json::List(program.refusals.clone())),
        ("warnings", Json::List(program.warnings)),
    ]);
    let failed = |mut result: Vec<(&'static str, Json)>, lines: Vec<Json>| {
        result.extend([
            ("output", Json::List(lines)),
            ("applied", Json::Bool(false)),
        ]);
        Ok(Compiled::of(Verb::RunTool, true, result))
    };
    if !program.refusals.is_empty() {
        return failed(result, Vec::new());
    }
    let tool = tools
        .iter()
        .find(|tool| tool.class == order.class && tool.function == order.function);
    let tool = tool.ok_or_else(|| {
        let named = [&order.class, ".", &order.function].concat();
        let mut left = left_out.iter();
        let left = left.find(|held| held.class == order.class && held.function == order.function);
        let why = match left {
            Some(held) => [&named, " is not a tool: ", &held.why].concat(),
            None => ["The project has no tool ", &named].concat(),
        };
        Refusal::new(Code::NotFound, why)
    })?;
    let arguments = arguments(workspace, tool, &order.arguments)?;
    let nodes = chosen(workspace, making, order)?;
    let cancel = &workspace.toolchain().cancel;
    let built = making.tooled(cancel);
    let (lines, tooled) = built.map_err(|why| stopped(workspace, making, why))?;
    going_on(workspace)?;
    let most = workspace.limits().items;
    let lines: Vec<_> = lines
        .iter()
        .take(most)
        .map(|held| line(held.level, &held.text, held.target))
        .collect();
    let Some(tooled) = tooled else {
        return failed(result, lines);
    };
    let proposal = making.preview_tool(
        &tooled,
        (&tool.class, &tool.function),
        &arguments,
        order
            .scene
            .as_deref()
            .map(|scene| (scene, nodes.as_slice())),
        cancel,
    );
    let proposal = proposal.map_err(|error| match error {
        ToolError::Cancelled => Refusal::new(Code::Cancelled, error.to_string()),
        ToolError::Failed(why) => {
            let refusal = stopped(workspace, making, why);
            match refusal.code {
                Code::BuildFailed => Refusal::new(Code::ToolFailed, refusal.message),
                _ => refusal,
            }
        }
    })?;
    result.push(("output", Json::List(lines)));
    result.extend(proposed(&proposal, most));
    let mut applied = false;
    let mut imported = Ok(());
    if order.apply {
        if order.seen.as_deref() != Some(&identity(&proposal)) {
            let why = "The tool no longer proposes what was seen; look again";
            return Err(Refusal::new(Code::StaleRevision, why));
        }
        going_on(workspace)?;
        if !proposal.is_empty() {
            let (published, again) = making.apply_tool(&proposal, cancel);
            published.map_err(|why| {
                let refusal = stopped(workspace, making, why);
                match refusal.code {
                    Code::BuildFailed => Refusal::new(Code::WriteFailed, refusal.message),
                    _ => refusal,
                }
            })?;
            applied = true;
            imported = again;
        }
    }
    let failed = imported.is_err();
    result.extend([
        ("applied", Json::Bool(applied)),
        (
            "import_error",
            imported.err().map_or(Json::Null, Json::Text),
        ),
    ]);
    Ok(Compiled::of(Verb::RunTool, failed, result))
}
