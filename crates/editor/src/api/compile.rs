//! Compiling the project without a window, and, each as a step of its own,
//! building its library and publishing it. The compiler is asked about the
//! whole project in memory; engine and Cargo work is that of the headless
//! commands, under the same trust.

use super::access::Workspace;
use super::catalog;
use super::check::{located, place, refusals_of, said};
use super::contract::{Code, Refusal, Revision, Verb, hex, identity, number, object, text};
use super::making::{admitted, consent, stopped};
use super::manifests::manifests;
use super::params::{Params, Window, wrong};
use super::project::{going_on, whole};
use super::query::{count, graph_json, symbol_json};
use crate::storage::Base;
use crate::studio::offers::Offers;
use crate::studio::{Folder, Making, Target, missing};
use builder::{Json, Level, Profile};
use compiler::{Generated, Input, compile as compiled};
use std::sync::Arc;
use visual::authoring::Authoring;
use visual::document::DocumentId;

/// What a verb that compiles the project came to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Compiled {
    pub(crate) verb: Verb,
    /// What was asked did not come about, as the result says.
    pub(crate) failed: bool,
    result: Vec<(&'static str, Json)>,
}

impl Compiled {
    pub(super) const fn of(verb: Verb, failed: bool, result: Vec<(&'static str, Json)>) -> Self {
        Self {
            verb,
            failed,
            result,
        }
    }

    pub(crate) fn json(&self) -> Json {
        let members = self.result.iter();
        Json::Object(
            members
                .map(|(name, held)| ((*name).to_owned(), held.clone()))
                .collect(),
        )
    }
}

/// What the compiler makes of the documents, and where it says so.
pub(super) struct Program {
    pub(super) generated: Option<Generated>,
    pub(super) refusals: Vec<Json>,
    pub(super) warnings: Vec<Json>,
}

fn absent(what: &str) -> Refusal {
    let message = ["The project has no ", what].concat();
    Refusal::new(Code::NotFound, message)
}

/// The library of the game, or with `tools` the tools of the Godot editor.
pub(super) fn program(
    workspace: &Workspace,
    held: &[Authoring],
    tools: bool,
) -> Result<Program, Refusal> {
    manifests(workspace)?;
    let input = if tools {
        Input::tools(held).ok_or_else(|| absent("documents of tools"))?
    } else if held.is_empty() {
        return Err(absent("documents"));
    } else {
        Input::project(held)
    };
    // The names the engine takes are refused here as a build refuses them.
    // Without a stored catalog they are only known to the engine itself.
    let offers = catalog::open(workspace).ok();
    let catalog = offers.as_ref().map(Offers::catalog);
    let made = input.and_then(|input| compiled(&input.against(catalog)));
    going_on(workspace)?;
    let found = |id: DocumentId| held.iter().find(|one| one.id() == id);
    let most = workspace.limits().items;
    let (refusals, mut warnings) = match &made {
        Ok(generated) => located((&[], &generated.warnings), most, &found),
        Err(refused) => refusals_of(refused, most, &found),
    };
    // What the build of the window warns of beside the compiler.
    let project = workspace
        .project()
        .is_ok()
        .then(|| workspace.folder().path());
    if !tools && let Some(folder) = project.and_then(Folder::of) {
        let cancel = &workspace.toolchain().cancel;
        let told = missing(&folder, held.iter(), cancel).into_iter();
        let told =
            told.map(|(origin, why)| said("missing_in_project", &why, origin.as_ref(), &found));
        warnings.extend(told.take(most.saturating_sub(warnings.len())));
    }
    Ok(Program {
        generated: made.ok(),
        refusals,
        warnings,
    })
}

pub(super) fn content_hash(generated: Option<&Generated>) -> Json {
    generated.map_or(Json::Null, |held| {
        Json::Text(hex(u128::from(held.identity()), 16))
    })
}

fn files(generated: Option<&Generated>) -> Json {
    let held = generated.map_or(&[][..], |held| held.files.as_slice());
    let held = held.iter().map(|file| {
        let revision = Revision(Base::of(file.text.as_bytes()));
        object([("path", text(&file.path)), ("revision", revision.json())])
    });
    Json::List(held.collect())
}

/// One page of the map from the generated text to what it was made from.
fn source_map(generated: Option<&Generated>, held: &[Authoring], window: Window) -> Json {
    let Some(generated) = generated else {
        return Json::Null;
    };
    let found = |id: DocumentId| held.iter().find(|one| one.id() == id);
    let spans = &generated.map.spans;
    let page = spans.iter().skip(window.offset).take(window.limit);
    let page: Vec<_> = page
        .map(|span| {
            let file = usize::try_from(span.file).ok();
            let file = file.and_then(|at| generated.files.get(at));
            let origin = generated.map.sites.get(span.site);
            let [document, graph, node, pin, symbol] = place(origin, &found);
            object([
                ("file", file.map_or(Json::Null, |file| text(&file.path))),
                ("start", number(u64::from(span.start))),
                ("end", number(u64::from(span.end))),
                document,
                graph,
                node,
                pin,
                symbol,
            ])
        })
        .collect();
    let next = window.offset.saturating_add(page.len());
    let next = if next < spans.len() {
        count(next)
    } else {
        Json::Null
    };
    object([
        ("total", count(spans.len())),
        ("offset", count(window.offset)),
        ("next", next),
        ("spans", Json::List(page)),
    ])
}

/// Compile the project and say what came of it. Nothing runs or is written.
pub(crate) fn compile(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let target = params.optional_text("target")?;
    let tools = match target.as_deref() {
        None | Some("game") => false,
        Some("tools") => true,
        Some(_) => return Err(wrong("target", "\"game\" or \"tools\"")),
    };
    let window = params.window(workspace.limits().items)?;
    params.end()?;
    going_on(workspace)?;
    let held = whole(workspace)?;
    let program = program(workspace, &held, tools)?;
    let generated = program.generated.as_ref();
    Ok(Compiled {
        verb: Verb::Compile,
        failed: generated.is_none(),
        result: Vec::from([
            ("target", text(if tools { "tools" } else { "game" })),
            ("compiles", Json::Bool(generated.is_some())),
            ("content_hash", content_hash(generated)),
            ("refusals", Json::List(program.refusals)),
            ("warnings", Json::List(program.warnings)),
            ("files", files(generated)),
            ("source_map", source_map(generated, &held, window)),
        ]),
    })
}

pub(super) fn profile(params: &mut Params) -> Result<Profile, Refusal> {
    profile_named(&params.text("profile")?)
}

pub(super) fn profile_named(name: &str) -> Result<Profile, Refusal> {
    match name {
        "debug" => Ok(Profile::Debug),
        "release" => Ok(Profile::Release),
        _ => Err(wrong("profile", "\"debug\" or \"release\"")),
    }
}

pub(super) const fn named(profile: Profile) -> &'static str {
    match profile {
        Profile::Debug => "debug",
        Profile::Release => "release",
    }
}

/// A line of the build and the place it leads to.
pub(super) fn line(level: Level, message: &str, target: Option<Target>) -> Json {
    let [document, graph, node, symbol] = leads(target);
    let severity = match level {
        Level::Error => "error",
        Level::Warning => "warning",
        Level::Note | Level::Help => "note",
    };
    object([
        ("severity", text(severity)),
        ("message", text(message)),
        ("document", document),
        ("graph", graph),
        ("node", node),
        ("symbol", symbol),
    ])
}

/// The document, graph, node and declaration of `target`, each when it is one.
pub(super) fn leads(target: Option<Target>) -> [Json; 4] {
    let (mut document, mut graph, mut node, mut symbol) =
        (Json::Null, Json::Null, Json::Null, Json::Null);
    let named = |held: u128| identity(DocumentId::new(held));
    match target {
        Some(Target::Node {
            document: in_document,
            graph: in_graph,
            node: at,
        }) => {
            document = named(in_document);
            graph = graph_json(in_graph);
            node = count(at.number());
        }
        Some(Target::Graph {
            document: in_document,
            graph: in_graph,
            ..
        }) => {
            document = named(in_document);
            graph = graph_json(in_graph);
        }
        Some(
            Target::Declaration {
                document: in_document,
                symbol: of,
            }
            | Target::Beat {
                document: in_document,
                symbol: of,
                ..
            }
            | Target::State {
                document: in_document,
                symbol: of,
                ..
            }
            | Target::Machine {
                document: in_document,
                symbol: of,
                ..
            }
            | Target::Part {
                document: in_document,
                symbol: of,
                ..
            },
        ) => {
            document = named(in_document);
            symbol = symbol_json(of);
        }
        None => {}
    }
    [document, graph, node, symbol]
}

pub(super) fn artifact(generation: &builder::Generation) -> Json {
    let library = crate::storage::display(generation.library());
    object([
        ("generation", number(generation.number())),
        ("identity", text(generation.identity())),
        ("library", text(&library)),
    ])
}

/// What came of a build, with the lines it left.
pub(super) struct Built {
    profile: Profile,
    program: Program,
    content_hash: Json,
    /// Null when nothing was built.
    pub(super) artifact: Json,
    /// What was built, for the crate of its tests to be written the same.
    pub(super) generated: Option<Arc<Generated>>,
    identity: Option<String>,
    lines: Vec<Json>,
}

impl Built {
    pub(super) fn answer(self, verb: Verb, published: bool) -> Compiled {
        let failed = self.artifact == Json::Null;
        Compiled {
            verb,
            failed,
            result: Vec::from([
                ("profile", text(named(self.profile))),
                ("compiles", Json::Bool(self.program.generated.is_some())),
                ("content_hash", self.content_hash),
                ("refusals", Json::List(self.program.refusals)),
                ("warnings", Json::List(self.program.warnings)),
                ("output", Json::List(self.lines)),
                ("built", self.artifact),
                ("published", Json::Bool(published)),
            ]),
        }
    }
}

/// Build the library in the store of the editor. The project is not written to.
pub(super) fn built(workspace: &Workspace, making: &Making) -> Result<Built, Refusal> {
    let held = whole(workspace)?;
    let program = program(workspace, &held, false)?;
    let mut done = Built {
        profile: making.profile,
        content_hash: Json::Null,
        program,
        artifact: Json::Null,
        generated: None,
        identity: None,
        lines: Vec::new(),
    };
    if done.program.generated.is_none() {
        return Ok(done);
    }
    let cancel = &workspace.toolchain().cancel;
    let folder = Folder::of(&making.project);
    // A grant is of a place: the name may lead elsewhere by now.
    let folder = folder.filter(|folder| {
        let warrant = making.warrant.as_ref();
        warrant.is_none_or(|warrant| warrant.is_for(folder.path()))
    });
    let folder = folder.ok_or_else(|| {
        let why = String::from("The folder of the project moved");
        stopped(workspace, making, why)
    })?;
    let finished = making.built(&folder, cancel);
    let finished = finished.map_err(|why| stopped(workspace, making, why))?;
    going_on(workspace)?;
    let lines = finished.lines.iter().take(workspace.limits().items);
    done.lines = lines
        .map(|held| line(held.level, &held.text, held.target))
        .collect();
    let Some(candidate) = finished.candidate else {
        let why = finished.lines.iter().map(|held| held.text.as_str());
        let why = stopped(workspace, making, why.collect::<Vec<_>>().join("\n"));
        return match why.code {
            Code::BuildFailed => Ok(done),
            _ => Err(why),
        };
    };
    done.content_hash = content_hash(finished.generated.as_deref());
    done.generated = finished.generated;
    done.identity = Some(candidate.generation.identity().to_owned());
    done.artifact = artifact(&candidate.generation);
    Ok(done)
}

/// Build the project with Cargo and the engine, and publish nothing.
pub(crate) fn build(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let profile = profile(&mut params)?;
    params.end()?;
    let making = admitted(workspace, profile)?;
    going_on(workspace)?;
    Ok(built(workspace, &making)?.answer(Verb::Build, false))
}

/// Build the project and put its library in it. What does not build is told as
/// by [`build`], and nothing is published.
pub(crate) fn publish(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let profile = profile(&mut params)?;
    let accepted = consent(params.optional_text("accept_changes")?);
    params.end()?;
    let making = Making {
        consent: accepted,
        ..admitted(workspace, profile)?
    };
    going_on(workspace)?;
    let mut done = built(workspace, &making)?;
    if done.artifact == Json::Null {
        return Ok(done.answer(Verb::Publish, false));
    }
    let made = making.run(&workspace.toolchain().cancel);
    let made = made.map_err(|why| stopped(workspace, &making, why))?;
    // What was published is what is answered, should a document have changed.
    let generation = made.generation.as_ref();
    if generation.map(builder::Generation::identity) != done.identity.as_deref() {
        done.content_hash = Json::Null;
    }
    done.artifact = generation.map_or(Json::Null, artifact);
    let notes = made.notes.iter().take(workspace.limits().items);
    done.lines = notes.map(|held| line(Level::Note, held, None)).collect();
    Ok(done.answer(Verb::Publish, true))
}
