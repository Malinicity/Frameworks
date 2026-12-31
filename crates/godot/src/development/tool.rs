//! Runs one tool of a project in a temporary project and writes what it proposes. The scene the
//! tool looks at is a copy: the tool's changes are made to it and saved there, and the application
//! that asked reads the bytes before and after. Nothing here touches the real project. The
//! question is in `request.json` and the answer goes to `response.json`, both in the temporary
//! project, with a token that must come back as it went.

mod arguments;
mod buses;
mod compose;
mod depends;
mod owners;
mod refs;
mod sets;

use self::compose::Stop;
use self::sets::{Report, Set, apply, planned};
use super::dict::{plain_list, text};
use godot::classes::ResourceLoader;
use godot::classes::file_access::ModeFlags;
use godot::classes::packed_scene::GenEditState;
use godot::classes::resource_loader::CacheMode;
use godot::classes::{
    ClassDb, FileAccess, Json, Node, PackedScene, PortableCompressedTexture2D, Resource,
};
use godot::global::var_to_str;
use godot::prelude::*;

const REQUEST: &str = "res://request.json";
const RESPONSE: &str = "res://response.json";
const VERSION: i64 = 1;
const MARKER: &str = "FRAMEWORKS_TOOL_PASS";

/// What the tool was asked.
struct Asked {
    class: String,
    function: String,
    /// What the function takes, as texts.
    arguments: VarArray,
    /// The scene and the nodes chosen in it, as place and class.
    scene: Option<(String, Vec<(String, String)>)>,
    /// The binary models whose dependencies are wanted when files are to move.
    containers: VarArray,
    /// A scene to compose, and the edits in the order to make them: no function is run then.
    composed: Option<(String, VarArray)>,
}

fn read() -> Result<(String, Asked), String> {
    let held = FileAccess::get_file_as_string(REQUEST).to_string();
    let parsed = Json::parse_string(&held);
    let dictionary = parsed
        .try_to::<VarDictionary>()
        .map_err(|_| String::from("tool: the question is not well formed"))?;
    // The engine reads every number of a text of JSON as a real one.
    let version = dictionary
        .get("version")
        .and_then(|value| value.try_to::<f64>().ok());
    if version != Some(VERSION as f64) {
        return Err(String::from("tool: the question is of another version"));
    }
    let has_scene = dictionary
        .get("has_scene")
        .and_then(|value| value.try_to::<bool>().ok())
        == Some(true);
    let scene = if has_scene {
        let mut chosen = Vec::new();
        for item in plain_list(&dictionary, "selection").iter_shared() {
            let pair = item
                .try_to::<VarArray>()
                .map_err(|_| String::from("tool: a chosen node is not well formed"))?;
            let at = |index: usize| pair.get(index).map(|value| value.stringify().to_string());
            let (Some(node), Some(class)) = (at(0), at(1)) else {
                return Err(String::from("tool: a chosen node is not well formed"));
            };
            chosen.push((node, class));
        }
        Some((text(&dictionary, "scene"), chosen))
    } else {
        None
    };
    let asked = Asked {
        class: text(&dictionary, "class"),
        function: text(&dictionary, "function"),
        arguments: plain_list(&dictionary, "arguments"),
        scene,
        containers: plain_list(&dictionary, "containers"),
        composed: dictionary.get("edits").map(|_| {
            (
                text(&dictionary, "composed"),
                plain_list(&dictionary, "edits"),
            )
        }),
    };
    Ok((text(&dictionary, "token"), asked))
}

fn call(class: &str, method: &str, arguments: &[Variant]) -> Variant {
    ClassDb::singleton().class_call_static(
        &StringName::from(class),
        &StringName::from(method),
        arguments,
    )
}

fn load(path: &str) -> Result<Gd<Resource>, String> {
    let held = ResourceLoader::singleton()
        .load_ex(path)
        .cache_mode(CacheMode::IGNORE)
        .done()
        .ok_or_else(|| ["tool: ", path, " cannot be loaded"].concat())?;
    if let Ok(scene) = held.clone().try_cast::<PackedScene>() {
        buses::declare_saved(&scene);
    }
    Ok(held)
}

/// The scene at `path` made into nodes, keeping as much of where they come from as `state` says.
fn instance_as(path: &str, state: GenEditState) -> Result<Gd<Node>, String> {
    let scene = load(path)?
        .try_cast::<PackedScene>()
        .map_err(|_| ["tool: ", path, " is not a scene"].concat())?;
    scene
        .instantiate_ex()
        .edit_state(state)
        .done()
        .ok_or_else(|| ["tool: ", path, " cannot be made"].concat())
}

fn place(root: &Gd<Node>, node: &Gd<Node>) -> String {
    if node == root {
        String::from(".")
    } else {
        root.get_path_to(node).to_string()
    }
}

/// The chosen nodes, found in `root` and of the class they were seen to be.
fn chosen(root: &Gd<Node>, wanted: &[(String, String)]) -> Result<Array<Gd<Node>>, String> {
    let mut found = Array::new();
    for (node, class) in wanted {
        let held = if node == "." {
            Some(root.clone())
        } else {
            root.try_get_node_as::<Node>(&NodePath::from(node.as_str()))
        };
        let held = held.ok_or_else(|| ["The scene has no node ", node].concat())?;
        if !held.is_class(class) {
            return Err(["The node ", node, " is not a ", class, " any more"].concat());
        }
        found.push(&held);
    }
    Ok(found)
}

fn rows(sets: &[Set]) -> VarArray {
    let mut rows = VarArray::new();
    for held in sets {
        let mut row = VarDictionary::new();
        row.set("file", &held.file.to_variant());
        row.set("node", &held.node.to_variant());
        row.set("property", &held.name.to_variant());
        row.set("before", &var_to_str(&held.before).to_string().to_variant());
        row.set("after", &var_to_str(&held.after).to_string().to_variant());
        rows.push(&row.to_variant());
    }
    rows
}

/// The rows of the report. One that names no file is about the scene the tool looks at.
fn reported(reports: &[Report], scene: &str) -> VarArray {
    let mut rows = VarArray::new();
    for held in reports {
        let asset = match held.asset.as_str() {
            "" => scene,
            asset => asset,
        };
        rows.push(&varray![held.severity.as_str(), asset, held.message.as_str()].to_variant());
    }
    rows
}

/// Run the function and say what it proposes, or why it proposes nothing.
fn execute(asked: &Asked) -> Result<VarDictionary, (Stop, i64)> {
    let given = arguments::made(&asked.arguments).map_err(|why| (why.into(), -1))?;
    let held = match &asked.scene {
        Some((scene, wanted)) => {
            // As the engine's editor makes a scene it opens: saved again, it keeps what an
            // instance in it holds differently from the scene it instances.
            let root = instance_as(scene, GenEditState::MAIN).map_err(|why| (why.into(), -1))?;
            match chosen(&root, wanted) {
                Ok(nodes) => Some((scene.clone(), root, nodes)),
                Err(why) => {
                    root.free();
                    return Err((why.into(), -1));
                }
            }
        }
        None => None,
    };
    let _ = call(&asked.class, "take_plan", &[]);
    if let Some((_, _, nodes)) = &held {
        let _ = call(
            &asked.class,
            "frameworks_bind_selection",
            &[nodes.to_variant()],
        );
    }
    let _ = call(&asked.class, &asked.function, &given);
    let fault = call(&asked.class, "fault_kind", &[])
        .stringify()
        .to_string();
    let site = call(&asked.class, "fault_site", &[])
        .try_to::<i64>()
        .map_or_else(|_| -1, |held| held.max(-1));
    let said: Result<VarArray, _> = call(&asked.class, "take_plan", &[]).try_to();
    let scene = held
        .as_ref()
        .map_or_else(String::new, |(scene, _, _)| scene.clone());
    let root = held.as_ref().map(|(_, root, _)| root.clone());
    let outcome = if fault.is_empty() {
        said.map_err(|_| {
            (
                Stop::Failed(String::from("The tool left a plan that is not well formed")),
                -1,
            )
        })
        .and_then(|said| planned(&said, root.as_ref(), &scene).map_err(|why| (why, -1)))
        .and_then(|plan| {
            // Who keeps each object is settled before any of them is changed.
            let held = (scene.as_str(), plan.nodes.is_some());
            let owners = owners::resolve(&plan.sets, root.as_ref(), held);
            let mut owners = owners.map_err(|why| (why.into(), -1))?;
            apply(&plan.sets).map_err(|why| (why.into(), -1))?;
            // A node added or taken out changes the scene, with or without a property set.
            let changed = plan
                .nodes
                .as_ref()
                .is_some_and(|held| !held.rows().is_empty());
            if let Some(root) = root.as_ref().filter(|_| changed) {
                owners.insert(scene.clone(), owners::Owner::Scene(root.clone()));
            }
            owners::save(&owners).map_err(|why| (why.into(), -1))?;
            Ok((plan, owners.into_keys().collect::<Vec<_>>()))
        })
    } else {
        // Without a scene there is no selection at all, which the fault alone
        // does not say.
        let missing = if held.is_none() && fault == "Null" {
            ", and no scene was chosen: the selection comes from one"
        } else {
            ""
        };
        Err((
            Stop::Failed(["The tool stopped (", &fault, "). Nothing changed", missing].concat()),
            site,
        ))
    };
    if let Some((_, root, _)) = held {
        root.free();
    }
    let (plan, files) = outcome?;
    let mut answer = VarDictionary::new();
    answer.set("reports", &reported(&plan.reports, &scene).to_variant());
    answer.set("sets", &rows(&plan.sets).to_variant());
    // A tool that planned no node change answers no rows.
    let nodes = plan
        .nodes
        .as_ref()
        .map_or_else(VarArray::new, compose::Planned::rows);
    answer.set("nodes", &nodes.to_variant());
    let mut moves = VarArray::new();
    for (from, to) in &plan.moves {
        moves.push(&varray![from.as_str(), to.as_str()].to_variant());
    }
    if !plan.moves.is_empty() {
        answer.set("depends", &depends::named(&asked.containers).to_variant());
    }
    answer.set("moves", &moves.to_variant());
    let listed: VarArray = files.iter().map(|file| file.to_variant()).collect();
    answer.set("files", &listed.to_variant());
    Ok(answer)
}

fn done(mut answer: VarDictionary) -> VarDictionary {
    answer.set("status", &"ok".to_variant());
    answer.set("why", &"".to_variant());
    answer.set("site", &(-1_i64).to_variant());
    answer
}

fn failed(why: &str, site: i64) -> VarDictionary {
    let mut answer = VarDictionary::new();
    answer.set("status", &"failed".to_variant());
    answer.set("why", &why.to_variant());
    answer.set("site", &site.to_variant());
    answer
}

/// The answer of what stopped: a failure in words, or a refusal of a change of a node.
fn stopped(stop: Stop, site: i64) -> VarDictionary {
    match stop {
        Stop::Failed(why) => failed(&why, site),
        Stop::Refused(refused) => {
            let mut answer = VarDictionary::new();
            answer.set("status", &"refused".to_variant());
            answer.set("code", &refused.code.to_variant());
            for (name, value) in &refused.fields {
                answer.set(*name, &value.to_variant());
            }
            answer
        }
    }
}

fn composed(scene: &str, edits: &VarArray) -> VarDictionary {
    match compose::run(scene, edits) {
        Ok(answer) => done(answer),
        Err(stop) => stopped(stop, -1),
    }
}

/// Read the question, run the tool and write the answer. The process ends well when the answer
/// is written, whatever it says.
pub(super) fn run() -> Result<String, String> {
    // As the engine's editor does, before anything is loaded: a compressed texture read without
    // this forgets its pixels, and saving what holds it would write none.
    PortableCompressedTexture2D::set_keep_all_compressed_buffers(true);
    let (token, asked) = read()?;
    let mut answer = match &asked.composed {
        Some((scene, edits)) => composed(scene, edits),
        None => match execute(&asked) {
            Ok(answer) => done(answer),
            Err((stop, site)) => stopped(stop, site),
        },
    };
    answer.set("version", &VERSION.to_variant());
    answer.set("token", &token.to_variant());
    let Some(mut file) = FileAccess::open(RESPONSE, ModeFlags::WRITE) else {
        return Err(String::from("tool: the answer cannot be written"));
    };
    file.store_string(&Json::stringify(&answer.to_variant()));
    Ok(String::from(MARKER))
}
