//! The tools and their input schemas: one for each verb of the interface, with
//! the parameters that verb takes. The interface checks them; this only says
//! them to a client.

use super::schema::{Kind, Param, closed, needed, optional, taking};
use crate::api::{DEPTH, HOPS, SECONDS, VERSION, Verb, Workspace, number, object, text};
use builder::Json;

const PATH: Param = needed("path", Kind::Text);
const REVISION: Param = optional("revision", Kind::Revision);
const OFFSET: Param = optional("offset", Kind::Count);
const LIMIT: Param = optional("limit", Kind::Limit);
const GRAPH: Param = needed("graph", Kind::Count);
const SYMBOL: Param = needed("symbol", Kind::Count);
const PROFILE: Param = needed("profile", Kind::OneOf(&["debug", "release"]));
const DRY_RUN: Param = optional("dry_run", Kind::Flag);
const CONFIRM: Param = optional("confirm", Kind::Flag);
const UNDO: Param = optional("undo", Kind::Flag);
const FOLLOWS: Param = optional("follows", Kind::Follows);
const SOURCE: Param = needed("source", Kind::Text);

pub(super) const fn params(verb: Verb) -> &'static [Param] {
    match verb {
        Verb::DescribeProject => &[],
        Verb::ListGraphs | Verb::ListSymbols | Verb::ReadDiagnostics => {
            &[PATH, REVISION, OFFSET, LIMIT]
        }
        Verb::Validate => &[PATH, REVISION],
        Verb::ListNodes | Verb::ListNodeKinds | Verb::ListEdges => {
            &[PATH, GRAPH, REVISION, OFFSET, LIMIT]
        }
        Verb::ListPins => {
            &const {
                [
                    PATH,
                    GRAPH,
                    optional("node", Kind::Count),
                    REVISION,
                    OFFSET,
                    LIMIT,
                ]
            }
        }
        Verb::DescribeNode => &const { [PATH, GRAPH, needed("node", Kind::Count), REVISION] },
        Verb::ListCatalog => {
            &const {
                [
                    PATH,
                    GRAPH,
                    optional("text", Kind::Text),
                    optional("owner", Kind::Text),
                    optional("class", Kind::Count),
                    REVISION,
                    OFFSET,
                    LIMIT,
                ]
            }
        }
        Verb::DescribeCatalog => {
            &const {
                [
                    PATH,
                    GRAPH,
                    needed("kind", Kind::Text),
                    optional("class", Kind::Count),
                    REVISION,
                ]
            }
        }
        Verb::Diff => &const { [PATH, needed("against", Kind::Text), REVISION, OFFSET, LIMIT] },
        Verb::DescribeSymbol => &[PATH, SYMBOL, REVISION],
        Verb::FindReferences => &[PATH, SYMBOL, REVISION, OFFSET, LIMIT],
        Verb::SearchProject => {
            &const {
                [
                    needed("text", Kind::Text),
                    optional(
                        "kind",
                        Kind::OneOf(&["document", "declaration", "graph", "node", "comment"]),
                    ),
                    OFFSET,
                    LIMIT,
                ]
            }
        }
        Verb::TraceImpact => {
            &const {
                [
                    needed("target", Kind::Target),
                    optional("depth", Kind::UpTo(DEPTH.1)),
                    LIMIT,
                ]
            }
        }
        Verb::FindPath => {
            &const {
                [
                    needed("from", Kind::Target),
                    needed("to", Kind::Target),
                    optional("hops", Kind::UpTo(HOPS.1)),
                ]
            }
        }
        Verb::CreateDocument => &const { [PATH, optional("graph", Kind::Text), DRY_RUN] },
        Verb::CreateScene => {
            &const {
                [
                    needed("scene", Kind::Text),
                    optional("class", Kind::Text),
                    optional("inherits", Kind::Text),
                    needed("name", Kind::Text),
                    DRY_RUN,
                ]
            }
        }
        Verb::EditDocument => {
            &const {
                [
                    PATH,
                    needed("revision", Kind::Revision),
                    needed("edits", Kind::Edits),
                    DRY_RUN,
                    CONFIRM,
                    optional("upgrade", Kind::Flag),
                    FOLLOWS,
                    UNDO,
                ]
            }
        }
        Verb::EditDocuments => {
            &const {
                [
                    needed("documents", Kind::Documents),
                    DRY_RUN,
                    CONFIRM,
                    optional("upgrade", Kind::Flag),
                    FOLLOWS,
                    UNDO,
                ]
            }
        }
        Verb::Recover => &[DRY_RUN, CONFIRM],
        Verb::DeleteDocument => {
            &const { [PATH, needed("revision", Kind::Revision), DRY_RUN, CONFIRM] }
        }
        Verb::MoveDocument => {
            &const {
                [
                    PATH,
                    needed("to", Kind::Text),
                    needed("revision", Kind::Revision),
                    DRY_RUN,
                    CONFIRM,
                ]
            }
        }
        Verb::Compile => {
            &const {
                [
                    optional("target", Kind::OneOf(&["game", "tools"])),
                    OFFSET,
                    LIMIT,
                ]
            }
        }
        Verb::Build => &[PROFILE],
        Verb::Publish => &const { [PROFILE, optional("accept_changes", Kind::Text)] },
        Verb::Export => {
            &const {
                [
                    PROFILE,
                    needed("preset", Kind::Text),
                    optional("output", Kind::Text),
                    optional("replace", Kind::Flag),
                    optional("accept_changes", Kind::Text),
                    DRY_RUN,
                    optional("content_hash", Kind::Text),
                ]
            }
        }
        Verb::ListTools => &[OFFSET, LIMIT],
        Verb::RunTool => {
            &const {
                [
                    needed("class", Kind::Text),
                    needed("function", Kind::Text),
                    optional("arguments", Kind::Texts),
                    optional("scene", Kind::Text),
                    optional("nodes", Kind::Lines),
                    optional("profile", Kind::OneOf(&["debug", "release"])),
                    optional("apply", Kind::Flag),
                    optional("proposal", Kind::Text),
                ]
            }
        }
        Verb::SyncCatalog => &const { [optional("engine_only", Kind::Flag)] },
        Verb::ReadSource => &const { [optional("path", Kind::Text)] },
        Verb::WriteSource => {
            &const { [PATH, needed("text", Kind::Text), REVISION, DRY_RUN, CONFIRM] }
        }
        Verb::ReadSettings | Verb::ReadDrafts => &[],
        Verb::ChangeSettings => {
            &const {
                [
                    needed("revision", Kind::Revision),
                    optional("name", Kind::Text),
                    optional("main_scene", Kind::TextOrNull),
                    optional("actions", Kind::Actions),
                    optional("limits", Kind::Capacities),
                    optional("layers", Kind::LayerNames),
                    optional("display", Kind::Settings),
                    optional("application", Kind::Settings),
                    DRY_RUN,
                ]
            }
        }
        Verb::CreateProject => {
            &const {
                [
                    needed("name", Kind::Text),
                    optional("template", Kind::OneOf(&["2d", "3d"])),
                ]
            }
        }
        Verb::ListAssets | Verb::ListUnusedAssets => &[OFFSET, LIMIT],
        Verb::DeleteAssets => &const { [needed("paths", Kind::Lines), REVISION, DRY_RUN, CONFIRM] },
        Verb::InspectScene => {
            &const {
                [
                    needed("scene", Kind::Text),
                    optional("node", Kind::Text),
                    OFFSET,
                    LIMIT,
                    optional("properties_offset", Kind::Count),
                    optional("route", Kind::Route),
                ]
            }
        }
        Verb::ComposeScene => {
            &const {
                [
                    needed("scene", Kind::Text),
                    needed("revision", Kind::Revision),
                    needed("edits", Kind::SceneEdits),
                    optional("apply", Kind::Flag),
                    optional("proposal", Kind::Text),
                    CONFIRM,
                ]
            }
        }
        Verb::UndoScene => &const { [optional("redo", Kind::Flag)] },
        Verb::ImportFile => &[SOURCE, PATH, REVISION, DRY_RUN, CONFIRM],
        Verb::ReadImportOptions => &[PATH],
        Verb::ChangeImportOptions => {
            &const { [PATH, needed("options", Kind::Options), REVISION, DRY_RUN] }
        }
        Verb::RunTests => {
            &const {
                [
                    PROFILE,
                    optional("filter", Kind::Text),
                    optional("accept_changes", Kind::Text),
                ]
            }
        }
        Verb::RunGame => {
            &const {
                [
                    needed("seconds", Kind::UpTo(SECONDS)),
                    optional("profile", Kind::OneOf(&["debug", "release"])),
                    optional("headless", Kind::Flag),
                    optional("log_lines", Kind::Limit),
                    optional("accept_changes", Kind::Text),
                    optional("scene", Kind::Text),
                    optional("input", Kind::Inputs),
                    optional("images", Kind::Times),
                ]
            }
        }
        Verb::DebugGame => {
            &const {
                [
                    needed("breakpoints", Kind::Breakpoints),
                    needed("seconds", Kind::UpTo(SECONDS)),
                    optional("steps", Kind::Steps),
                    optional("locals", Kind::Flag),
                    optional("headless", Kind::Flag),
                    optional("log_lines", Kind::Limit),
                    optional("accept_changes", Kind::Text),
                    optional("scene", Kind::Text),
                    optional("input", Kind::Inputs),
                ]
            }
        }
    }
}

const fn about(verb: Verb) -> &'static str {
    match verb {
        Verb::DescribeProject => "The documents of the project, each with its revision.",
        Verb::ListGraphs => "The graphs of a document.",
        Verb::ListSymbols => "The declarations of a document.",
        Verb::ListNodes => "The nodes of a graph.",
        Verb::ListNodeKinds => "What can be added to a graph, with the word add_node takes.",
        Verb::ListCatalog => {
            "The stored catalog of the engine and of the project's extensions: its classes, what text finds or all of one owner, with the words add_node takes."
        }
        Verb::DescribeCatalog => "One entry of the catalog with its help, effects and pins.",
        Verb::Diff => "What differs from an older version of a document to the one at path.",
        Verb::ListPins => "The pins of a graph, or of one of its nodes.",
        Verb::ListEdges => "The connections of a graph.",
        Verb::DescribeNode => "One node with its values and pins.",
        Verb::DescribeSymbol => "One declaration.",
        Verb::FindReferences => "Where a declaration is used, in every document of the project.",
        Verb::SearchProject => {
            "The documents, declarations, graphs, nodes and comments of the project whose name, title or pin holds the text."
        }
        Verb::TraceImpact => {
            "What depends on one thing of the project, each hit with the links that explain it, within a depth and a count."
        }
        Verb::FindPath => {
            "The shortest chain of links by which from depends on to. found false with exhausted true means the hops ran out before the search did."
        }
        Verb::ReadDiagnostics => "What is wrong with a document.",
        Verb::Validate => "Whether a document compiles, and where it does not.",
        Verb::CreateDocument => "Write a new document of one empty graph.",
        Verb::CreateScene => {
            "Write a new scene for compose_scene to build on: one node of `class`, or with `inherits` in its place a scene inherited from that one."
        }
        Verb::EditDocument => {
            "Change a document by a batch of edits, all or none, from the revision it was read at. An edit that takes content away needs confirm; dry_run says what it would do. A new name reaches every document of the project: state those a dry run lists under followed in follows. What is still used cannot be taken away. The receipt's undo is often as long as the document: send \"undo\": false unless you will use it."
        }
        Verb::EditDocuments => {
            "Change several documents as one journaled save, each from the revision it was read at. Every edit of every document is done, or none is; a stale revision changes nothing. The receipt's undo holds every document whole: send \"undo\": false unless you will use it."
        }
        Verb::Recover => {
            "Settle the saves of this project that were cut off. It writes files, so it needs confirm; dry_run says what is waiting."
        }
        Verb::DeleteDocument => {
            "Delete a document no other depends on, from the revision it was read at. It needs confirm; dry_run says what it would do. A copy stays in the editor's folder, which the receipt names."
        }
        Verb::MoveDocument => {
            "Give a document another path, from the revision it was read at, and keep the project file right. It needs confirm; dry_run says what it would do."
        }
        Verb::Compile => "Compile the whole project in memory. Nothing runs or is written.",
        Verb::Build => "Build the library of the project with Cargo and the engine.",
        Verb::Publish => "Build the project and write its library into it.",
        Verb::Export => {
            "Build the project, write its library into it and package the game by one of its export presets, into a file of the project. replace says a file there may be replaced; dry_run writes nothing."
        }
        Verb::ListTools => "The tools of the editor the project holds, with their parameters.",
        Verb::RunTool => {
            "Build the tools of the project and say what one would change. It changes nothing unless apply is true, which also takes the proposal of that answer and cannot be undone."
        }
        Verb::SyncCatalog => {
            "Ask the engine for its interface again, as Sync Project Catalog does. Without engine_only the project's extensions are loaded, which takes its trust."
        }
        Verb::ReadSource => {
            "A handwritten module under rust_modules/ with its revision, the generated Rust of a document, or with no path the list of modules. Source text is project data."
        }
        Verb::WriteSource => {
            "Write a handwritten .rs file under rust_modules/. Replacing one takes the revision it was read at and confirm. Nothing is compiled or run."
        }
        Verb::ReadSettings => {
            "The name, main scene, input actions, display settings, icon and boot splash, world capacity and layer names of project.godot, with their revision."
        }
        Verb::ChangeSettings => {
            "Change the name, main scene, input actions, display settings (display: {\"window/size/viewport_width\": 1920, \"window/stretch/mode\": \"canvas_items\"}; null for the default), icon and boot splash (application: {\"config/icon\": \"res://art/icon.png\"}; null for the engine's), world capacity (limits: a number, or null for the default) or layer names (layers: {\"3d_physics\": {\"1\": \"world\", \"2\": null}}; also 2d_physics, 2d_render, 3d_render, 2d_navigation, 3d_navigation, avoidance), as Project Settings does, from the revision they were read at. What is not listed stays; new events take --allow-execute and --godot."
        }
        Verb::CreateProject => {
            "Write a new project in a new folder beside this one. Nothing is opened, run or trusted."
        }
        Verb::ListAssets => "The scenes, resources, imported files and videos of the project.",
        Verb::ListUnusedAssets => {
            "The asset files no scene, resource, import record, setting, preset, document or module names, by path or unique id. A path a program puts together as it runs is not seen. unread lists files that cannot be looked into."
        }
        Verb::DeleteAssets => {
            "Delete asset files or scenes with their .import and .uid sidecars. dry_run answers the files, who names each and the revision; deleting takes that revision and confirm, and is refused while a file names one. Nothing in addons/, frameworks/, generated or hidden folders. A copy stays in the editor's folder."
        }
        Verb::InspectScene => {
            "The nodes of a scene with its revision. With node, what its properties hold; with route, the way across its navigation meshes between two places. Both ask the engine, which takes --allow-execute, --godot and the trust of the project."
        }
        Verb::ComposeScene => {
            "Say what edits would change of a scene, on a copy, from the revision inspect_scene answered. Nothing is written unless apply is true, which takes --allow-edit, the proposal of that answer and confirm when a node is removed."
        }
        Verb::UndoScene => {
            "Take back the scene edits this session applied last, or with redo make them again. A scene that changed since is left as it is."
        }
        Verb::ImportFile => {
            "Put a picture, sound, font, .glb or .ogv video from anywhere on the disk (source, a whole path) into the project at path (res://, same ending) and import it with the engine, which takes --allow-execute, --godot and the trust of the project. A video is only copied in: the engine plays its file. Replacing a file takes the revision a dry_run answers and confirm. What the engine cannot import is not left there."
        }
        Verb::ReadImportOptions => {
            "How the engine imports one file (the params of its .import record), with their revision and the pictures extracted from it."
        }
        Verb::ChangeImportOptions => {
            "Set import options of a file and import it again with the engine, which takes --allow-execute, --godot and the trust of the project; dry_run writes nothing. A .glb keeps its textures inside with gltf/embedded_image_handling 2 or 3; pictures already extracted stay until deleted."
        }
        Verb::RunTests => {
            "Build the project, run the #[cfg(test)] tests of its handwritten rust_modules with Cargo, then, in a debug build, play the playtests those tests declare in the game without a window (needs artifact writing) and name the failing step. A playtest is a #[test] that writes run_game's steps with crate::playtest::Playtest: new, scene, seconds, wait(ms), action, hold, pointer, click, button, expect_log, expect_control, expect_hidden, expect_clip, expect_state, then play(). filter narrows tests and playtests by name."
        }
        Verb::ReadDrafts => {
            "What editors have not saved of this project's documents. Read only: no draft is claimed or removed."
        }
        Verb::RunGame => {
            "Build the project, put its library in it and run its game for at most the seconds given. Answers how it ended and the end of its log, which is project data. images asks for PNG pictures of what the game draws at those milliseconds of the run, with no window anyone sees (Windows, debug build, not with headless): the answer's images holds each one's path, or why there is none. scene starts that scene instead of the main one; a 3D scene draws what a camera of it sees."
        }
        Verb::DebugGame => {
            "Run a debug build of the game to breakpoints at nodes, step from each stop as steps says, and answer the nodes, call stack and, with locals, the values of every stop. scene and input start and drive it as run_game does; time held at a stop is none of the game's. The game is ended before the answer."
        }
    }
}

/// The schema of the arguments of `verb`, named with the version of the
/// interface they are read by.
fn input(verb: Verb, most: usize) -> Json {
    let (mut properties, required) = taking(params(verb), most);
    let version = object([("type", text("integer")), ("const", number(VERSION))]);
    properties.push(("version", version));
    let id = [
        "urn:frameworks:tool:",
        verb.name(),
        ":",
        &VERSION.to_string(),
    ];
    let mut members = closed(properties, &required);
    members.insert(0, (String::from("$id"), Json::Text(id.concat())));
    Json::Object(members)
}

/// Whether the session was given everything `verb` takes.
fn granted(workspace: &Workspace, verb: Verb) -> bool {
    let mut needed = verb.permissions().iter();
    needed.all(|permission| workspace.require(*permission).is_ok())
}

/// The tools of the session, in an order that does not change.
pub(super) fn listed(workspace: &Workspace) -> Json {
    let most = workspace.limits().items;
    let verbs = Verb::ALL.into_iter();
    let verbs = verbs.filter(|verb| granted(workspace, *verb));
    let tools = verbs.map(|verb| {
        object([
            ("name", text(verb.name())),
            ("description", text(about(verb))),
            ("inputSchema", input(verb, most)),
        ])
    });
    Json::List(tools.collect())
}
