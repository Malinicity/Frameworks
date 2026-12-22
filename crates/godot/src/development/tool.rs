//! Runs one tool of a project in a temporary project and writes what it proposes. The scene the
//! tool looks at is a copy: the tool's changes are made to it and saved there, and the application
//! that asked reads the bytes before and after. Nothing here touches the real project. The
//! question is in `request.json` and the answer goes to `response.json`, both in the temporary
//! project, with a token that must come back as it went.

mod sets;

use self::sets::{Set, apply, planned, same};
use super::dict::{plain_list, text};
use godot::classes::file_access::ModeFlags;
use godot::classes::resource_loader::CacheMode;
use godot::classes::{ClassDb, FileAccess, Json, Node, PackedScene, Resource};
use godot::classes::{ResourceLoader, ResourceSaver};
use godot::global::var_to_str;
use godot::prelude::*;
use std::collections::BTreeSet;

const REQUEST: &str = "res://request.json";
const RESPONSE: &str = "res://response.json";
const VERSION: i64 = 1;
const MARKER: &str = "FRAMEWORKS_TOOL_PASS";

/// What the tool was asked.
struct Asked {
    class: String,
    function: String,
    /// The scene and the nodes chosen in it, as place and class.
    scene: Option<(String, Vec<(String, String)>)>,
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
        scene,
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
    ResourceLoader::singleton()
        .load_ex(path)
        .cache_mode(CacheMode::IGNORE)
        .done()
        .ok_or_else(|| ["tool: ", path, " cannot be loaded"].concat())
}

fn instance(path: &str) -> Result<Gd<Node>, String> {
    let scene = load(path)?
        .try_cast::<PackedScene>()
        .map_err(|_| ["tool: ", path, " is not a scene"].concat())?;
    scene
        .instantiate()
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

/// The nodes of a scene as place, class and owner: what saving must not change.
fn shape(root: &Gd<Node>) -> Vec<String> {
    let mut found = Vec::new();
    let mut waiting = vec![root.clone()];
    while let Some(node) = waiting.pop() {
        let owner = node
            .get_owner()
            .map_or_else(String::new, |held| place(root, &held));
        let groups = node.get_groups().len();
        found.push(
            [
                &place(root, &node),
                "|",
                &node.get_class().to_string(),
                "|",
                &owner,
                "|",
                &groups.to_string(),
            ]
            .concat(),
        );
        waiting.extend(node.get_children().iter_shared());
    }
    found.sort();
    found
}

/// Save what the sets changed, in the copy, and check that the files say the same afterwards.
fn save(sets: &[Set], root: Option<&Gd<Node>>, scene: &str) -> Result<BTreeSet<String>, String> {
    let files: BTreeSet<String> = sets.iter().map(|held| held.file.clone()).collect();
    for file in &files {
        if let (Some(root), true) = (root, file == scene) {
            let before = shape(root);
            let mut packed = PackedScene::new_gd();
            if packed.pack(root) != godot::global::Error::OK {
                return Err([file, " cannot be packed"].concat());
            }
            let saved = ResourceSaver::singleton()
                .save_ex(&packed)
                .path(file.as_str())
                .done();
            if saved != godot::global::Error::OK {
                return Err([file, " cannot be saved"].concat());
            }
            let again = instance(file)?;
            let verdict = shape(&again) == before;
            let held = sets
                .iter()
                .filter(|held| held.file == *file && !held.node.is_empty());
            let values = held.clone().all(|held| {
                let node = if held.node == "." {
                    Some(again.clone())
                } else {
                    again.try_get_node_as::<Node>(&NodePath::from(held.node.as_str()))
                };
                node.is_some_and(|node| same(&node.get(held.name.as_str()), &held.after))
            });
            again.free();
            if !verdict || !values {
                return Err([
                    file,
                    " does not say the same when it is read again; nothing was proposed",
                ]
                .concat());
            }
        } else {
            let object = sets
                .iter()
                .find(|held| held.file == *file)
                .map(|held| held.object.clone());
            let resource = object
                .and_then(|held| held.try_cast::<Resource>().ok())
                .ok_or_else(|| [file, " has no resource to save"].concat())?;
            let saved = ResourceSaver::singleton()
                .save_ex(&resource)
                .path(file.as_str())
                .done();
            if saved != godot::global::Error::OK {
                return Err([file, " cannot be saved"].concat());
            }
        }
    }
    Ok(files)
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

/// Run the function and say what it proposes, or why it proposes nothing.
fn execute(asked: &Asked) -> Result<VarDictionary, (String, i64)> {
    let held = match &asked.scene {
        Some((scene, wanted)) => {
            let root = instance(scene).map_err(|why| (why, -1))?;
            match chosen(&root, wanted) {
                Ok(nodes) => Some((scene.clone(), root, nodes)),
                Err(why) => {
                    root.free();
                    return Err((why, -1));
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
    let _ = call(&asked.class, &asked.function, &[]);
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
                String::from("The tool left a plan that is not well formed"),
                -1,
            )
        })
        .and_then(|said| planned(&said, root.as_ref(), &scene).map_err(|why| (why, -1)))
        .and_then(|plan| {
            apply(&plan.sets).map_err(|why| (why, -1))?;
            let files = save(&plan.sets, root.as_ref(), &scene).map_err(|why| (why, -1))?;
            Ok((plan, files))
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
            ["The tool stopped (", &fault, "). Nothing changed", missing].concat(),
            site,
        ))
    };
    if let Some((_, root, _)) = held {
        root.free();
    }
    let (plan, files) = outcome?;
    let mut answer = VarDictionary::new();
    answer.set("sets", &rows(&plan.sets).to_variant());
    let mut moves = VarArray::new();
    for (from, to) in &plan.moves {
        moves.push(&varray![from.as_str(), to.as_str()].to_variant());
    }
    answer.set("moves", &moves.to_variant());
    let listed: VarArray = files.iter().map(|file| file.to_variant()).collect();
    answer.set("files", &listed.to_variant());
    Ok(answer)
}

/// Read the question, run the tool and write the answer. The process ends well when the answer
/// is written, whatever it says.
pub(super) fn run() -> Result<String, String> {
    let (token, asked) = read()?;
    let mut answer = match execute(&asked) {
        Ok(mut done) => {
            done.set("status", &"ok".to_variant());
            done.set("why", &"".to_variant());
            done.set("site", &(-1_i64).to_variant());
            done
        }
        Err((why, site)) => {
            let mut failed = VarDictionary::new();
            failed.set("status", &"failed".to_variant());
            failed.set("why", &why.to_variant());
            failed.set("site", &site.to_variant());
            failed
        }
    };
    answer.set("version", &VERSION.to_variant());
    answer.set("token", &token.to_variant());
    let Some(mut file) = FileAccess::open(RESPONSE, ModeFlags::WRITE) else {
        return Err(String::from("tool: the answer cannot be written"));
    };
    file.store_string(&Json::stringify(&answer.to_variant()));
    Ok(String::from(MARKER))
}
