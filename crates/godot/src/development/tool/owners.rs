//! Which file keeps each object a tool changes, and whether the saved file says what the objects
//! hold. Every file is saved once, through the root that owns all that was changed in it, and read
//! back without anything cached.

use super::place;
use super::sets::Set;
use godot::classes::packed_scene::GenEditState;
use godot::classes::resource_loader::CacheMode;
use godot::classes::{
    FileAccess, FontFile, Node, Object, PackedScene, PortableCompressedTexture2D, Resource,
    ResourceLoader, ResourceSaver, ResourceUid,
};
use godot::global::{Error, var_to_str};
use godot::prelude::*;
use godot::register::info::PropertyUsageFlags;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// The flag of a connection that is saved with its scene.
const PERSIST: i64 = 2;

/// The root a file is saved through.
pub(super) enum Owner {
    Scene(Gd<Node>),
    Resource(Gd<Resource>),
}

/// What a file holds, as place and property, and where each object in it is.
#[derive(Default)]
struct Said {
    values: BTreeMap<(String, String), String>,
    held: BTreeMap<i64, String>,
    waiting: VecDeque<(String, Gd<Resource>)>,
}

impl Said {
    fn of(owner: &Owner, file: &str) -> Self {
        let mut said = Self::default();
        match owner {
            Owner::Scene(root) => said.scene(root, file),
            Owner::Resource(resource) => {
                said.held
                    .insert(resource.instance_id().to_i64(), String::new());
                said.waiting.push_back((String::new(), resource.clone()));
            }
        }
        while let Some((at, resource)) = said.waiting.pop_front() {
            said.set(&at, "#class", resource.get_class().to_string());
            let path = resource.get_path().to_string();
            if let Some((_, id)) = path.split_once("::") {
                said.set(&at, "#id", id.to_owned());
            }
            said.properties(&at, &resource.upcast::<Object>(), file);
        }
        said
    }

    fn set(&mut self, at: &str, name: &str, value: String) {
        self.values.insert((at.to_owned(), name.to_owned()), value);
    }

    fn scene(&mut self, root: &Gd<Node>, file: &str) {
        let mut waiting = VecDeque::from([root.clone()]);
        while let Some(node) = waiting.pop_front() {
            let at = place(root, &node);
            self.held.insert(node.instance_id().to_i64(), at.clone());
            self.set(&at, "#class", node.get_class().to_string());
            let owner = node.get_owner();
            let owner = owner.map_or_else(String::new, |held| place(root, &held));
            self.set(&at, "#owner", owner);
            if node != *root {
                let instance = node.get_scene_file_path();
                self.set(&at, "#index", node.get_index().to_string());
                self.set(&at, "#instance", instance.to_string());
                // Only an instance is editable: a node made local keeps the flag and writes none.
                let editable = !instance.is_empty() && root.is_editable_instance(&node);
                self.set(&at, "#editable", editable.to_string());
            }
            let groups = node.get_groups();
            let groups: BTreeSet<String> = groups
                .iter_shared()
                .map(|held| held.to_string())
                .filter(|held| !held.starts_with('_'))
                .collect();
            self.set(&at, "#groups", Vec::from_iter(groups).join("\n"));
            self.set(&at, "#connections", connections(root, &node));
            self.properties(&at, &node.clone().upcast::<Object>(), file);
            waiting.extend(node.get_children().iter_shared());
        }
    }

    fn properties(&mut self, at: &str, object: &Gd<Object>, file: &str) {
        // The glyphs of a font that holds its bytes are made from them whenever text is
        // measured, so they are no part of what a file has to say.
        let font = object.clone().try_cast::<FontFile>();
        let made = font.is_ok_and(|font| !font.get_data().is_empty());
        for item in object.get_property_list().iter_shared() {
            let usage = item
                .get("usage")
                .and_then(|value| value.try_to::<i64>().ok());
            let stored = PropertyUsageFlags::STORAGE.ord() as i64;
            if usage.is_none_or(|usage| usage & stored == 0) {
                continue;
            }
            let Some(name) = item.get("name").map(|value| value.stringify().to_string()) else {
                continue;
            };
            if made && name.starts_with("cache/") {
                continue;
            }
            let value = self.value(&object.get(name.as_str()), [at, "/", &name].concat(), file);
            self.set(at, &name, value);
        }
    }

    /// A value as text. A resource of this file is named by where it was first seen, so that what
    /// is shared stays shared; any other by its path.
    fn value(&mut self, value: &Variant, at: String, file: &str) -> String {
        match value.get_type() {
            VariantType::OBJECT => {
                // A node is told by its place: the one read again is another object.
                if let Ok(Some(node)) = value.try_to::<Option<Gd<Node>>>() {
                    return ["node ", &lineage(&node)].concat();
                }
                let Ok(resource) = value.try_to::<Gd<Resource>>() else {
                    return value.stringify().to_string();
                };
                let path = resource.get_path().to_string();
                let inside = path.is_empty() || path.starts_with(&[file, "::"].concat());
                if !inside {
                    return ["external ", &path].concat();
                }
                let id = resource.instance_id().to_i64();
                if let Some(seen) = self.held.get(&id) {
                    return ["sub ", seen].concat();
                }
                self.held.insert(id, at.clone());
                self.waiting.push_back((at.clone(), resource));
                ["sub ", &at].concat()
            }
            VariantType::ARRAY => {
                let items: Vec<String> = (0..length(value))
                    .map(|index| {
                        let item = value.call("get", &[index.to_variant()]);
                        self.value(&item, [&at, "/", &index.to_string()].concat(), file)
                    })
                    .collect();
                ["[", &items.join(", "), "]"].concat()
            }
            VariantType::DICTIONARY => {
                // The engine writes the keys in their order, so the order they were added in
                // is not something a file says. Read in one order, what is shared is named
                // the same way on both sides too.
                let keys = value.call("keys", &[]);
                let keys: BTreeMap<String, Variant> = (0..length(&keys))
                    .map(|index| keys.call("get", &[index.to_variant()]))
                    .map(|key| (var_to_str(&key).to_string(), key))
                    .collect();
                let items: Vec<String> = keys
                    .into_iter()
                    .map(|(said, key)| {
                        let item = value.call("get", std::slice::from_ref(&key));
                        let item = self.value(&item, [&at, "/", &said].concat(), file);
                        [said, item].join(": ")
                    })
                    .collect();
                ["{", &items.join(", "), "}"].concat()
            }
            _ => var_to_str(value).to_string(),
        }
    }

    /// Where a compressed texture held here has no data to write: the file would say the same
    /// as the memory, and the pixels would be gone.
    fn without_pixels(&self) -> Option<&str> {
        let empty = |id: i64| {
            let held = Gd::<Object>::try_from_instance_id(InstanceId::from_i64(id)).ok()?;
            let texture = held.try_cast::<PortableCompressedTexture2D>().ok()?;
            let data = texture.get("_data").try_to::<PackedByteArray>().ok()?;
            data.is_empty().then_some(())
        };
        let found = self.held.iter().find(|(id, _)| empty(**id).is_some());
        found.map(|(_, at)| at.as_str())
    }

    /// The first thing `other` does not say the same, apart from ids it only now has.
    fn differs(&self, other: &Self) -> Option<String> {
        let lost = self
            .values
            .iter()
            .find(|(key, value)| other.values.get(*key) != Some(*value))
            .map(|(key, _)| key);
        let added = other
            .values
            .keys()
            .find(|key| key.1 != "#id" && !self.values.contains_key(*key));
        lost.or(added)
            .map(|(at, name)| [at.as_str(), " ", name].concat())
    }
}

/// The names from the top of the scene down to `node`.
fn lineage(node: &Gd<Node>) -> String {
    let parents = std::iter::successors(Some(node.clone()), |held| held.get_parent());
    let mut names: Vec<String> = parents
        .filter(|held| held.get_parent().is_some())
        .map(|held| held.get_name().to_string())
        .collect();
    names.reverse();
    names.join("/")
}

/// How many an array holds.
fn length(list: &Variant) -> i64 {
    let size = list.call("size", &[]).try_to::<i64>();
    size.into_iter().sum()
}

fn connections(root: &Gd<Node>, node: &Gd<Node>) -> String {
    let mut found = BTreeSet::new();
    for signal in node.get_signal_list().iter_shared() {
        let Some(name) = signal
            .get("name")
            .map(|value| value.stringify().to_string())
        else {
            continue;
        };
        let list = node.get_signal_connection_list(name.as_str());
        for held in list.iter_shared() {
            let flags = held
                .get("flags")
                .and_then(|value| value.try_to::<i64>().ok());
            let callable = held
                .get("callable")
                .and_then(|value| value.try_to::<Callable>().ok());
            let (Some(flags), Some(callable)) = (flags, callable) else {
                continue;
            };
            if flags & PERSIST == 0 {
                continue;
            }
            let target = callable
                .object()
                .and_then(|held| held.try_cast::<Node>().ok())
                .map(|held| place(root, &held));
            let method = callable.method_name().map(|held| held.to_string());
            found.insert(
                [
                    name.clone(),
                    target.into_iter().collect(),
                    method.into_iter().collect(),
                    flags.to_string(),
                ]
                .join(" "),
            );
        }
    }
    Vec::from_iter(found).join("\n")
}

fn fresh(file: &str) -> Result<Gd<Resource>, String> {
    ResourceLoader::singleton()
        .load_ex(file)
        .cache_mode(CacheMode::IGNORE_DEEP)
        .done()
        .ok_or_else(|| ["tool: ", file, " cannot be read again"].concat())
}

/// What `file` holds on disk, read with nothing cached. A scene is made as the scenes that are
/// changed are, so that it is compared with one made the same way.
fn on_disk(file: &str, scene: bool) -> Result<Said, String> {
    let held = fresh(file)?;
    if !scene {
        return Ok(Said::of(&Owner::Resource(held), file));
    }
    let root = held
        .try_cast::<PackedScene>()
        .ok()
        .and_then(|held| held.instantiate_ex().edit_state(GenEditState::MAIN).done())
        .ok_or_else(|| ["tool: ", file, " cannot be made"].concat())?;
    let owner = Owner::Scene(root.clone());
    let said = Said::of(&owner, file);
    root.free();
    Ok(said)
}

/// The engine saves what is inside an instance only while the instance is editable. Each one the
/// file already writes into is made so, or saving would drop what it holds differently there.
fn keep_overrides(file: &str, root: &Gd<Node>) -> Result<(), String> {
    let scene = fresh(file)?.try_cast::<PackedScene>().ok();
    let state = scene
        .and_then(|held| held.get_state())
        .ok_or_else(|| ["tool: ", file, " cannot be read again"].concat())?;
    let written = (0..state.get_node_count()).map(|index| state.get_node_path(index));
    let connected = 0..state.get_connection_count();
    let connected = connected.map(|index| state.get_connection_source(index));
    for path in written.chain(connected) {
        let mut held = root.get_node_or_null(&path);
        while let Some(node) = held.filter(|node| node != root) {
            if let Some(owner) = node.get_owner().filter(|owner| owner != root) {
                root.clone().set_editable_instance(&owner, true);
            }
            held = node.get_parent();
        }
    }
    Ok(())
}

/// Whether the scene held under `root` says what its file says, so that saving it changes only
/// what is then changed. What it writes inside instances is then marked to be saved again.
pub(super) fn faithful(file: &str, root: &Gd<Node>) -> Result<(), String> {
    let said = Said::of(&Owner::Scene(root.clone()), file);
    match said.differs(&on_disk(file, true)?) {
        Some(what) => Err([file, " is not as the tool holds it: ", &what].concat()),
        None => keep_overrides(file, root),
    }
}

/// The owner of each file the sets change. A change whose object is not held by that owner is
/// refused before anything is set. A scene whose nodes were `changed` was held to its file before
/// the first change, and no longer can be.
pub(super) fn resolve(
    sets: &[Set],
    root: Option<&Gd<Node>>,
    (scene, changed): (&str, bool),
) -> Result<BTreeMap<String, Owner>, String> {
    let mut owners = BTreeMap::new();
    for file in sets.iter().map(|held| &held.file) {
        if owners.contains_key(file) {
            continue;
        }
        let owner = match root {
            Some(root) if file == scene => Owner::Scene(root.clone()),
            _ => {
                if file.ends_with(".tscn") || file.ends_with(".scn") {
                    return Err([
                        file,
                        " is a scene the tool was not run on, and nothing of it can be saved safely",
                    ]
                    .concat());
                }
                let whole = sets
                    .iter()
                    .find(|held| held.file == *file && held.node.is_empty())
                    .and_then(|held| held.object.clone().try_cast::<Resource>().ok());
                let whole = whole.or_else(|| ResourceLoader::singleton().load(file.as_str()));
                Owner::Resource(whole.ok_or_else(|| [file, " cannot be loaded"].concat())?)
            }
        };
        let said = Said::of(&owner, file);
        let stray = sets
            .iter()
            .filter(|held| held.file == *file)
            .find(|held| !said.held.contains_key(&held.object.instance_id().to_i64()));
        if let Some(held) = stray {
            return Err([
                &held.name,
                " is set on something ",
                file,
                " is not seen to hold",
            ]
            .concat());
        }
        let whole = matches!(owner, Owner::Scene(_));
        if !(whole && changed) {
            if let Some(what) = said.differs(&on_disk(file, whole)?) {
                return Err([file, " is not as the tool holds it: ", &what].concat());
            }
            if let Owner::Scene(root) = &owner {
                keep_overrides(file, root)?;
            }
        }
        owners.insert(file.clone(), owner);
    }
    Ok(owners)
}

/// The unique id written in the header of a resource of text.
fn header_uid(file: &str) -> Option<String> {
    let text = FileAccess::get_file_as_string(file).to_string();
    let rest = text.lines().next()?.split_once(" uid=\"")?.1;
    rest.split('"').next().map(str::to_owned)
}

/// The engine saves without the id of a file when no editor keeps its ids: it is put back.
fn keep_uid(file: &str, uid: &str) -> bool {
    if header_uid(file).as_deref() == Some(uid) {
        return true;
    }
    let id = ResourceUid::singleton().text_to_id(uid);
    ResourceSaver::singleton().set_uid(file, id) == Error::OK
        && header_uid(file).as_deref() == Some(uid)
}

/// Save each owner once and check that the file says what the objects hold.
pub(super) fn save(owners: &BTreeMap<String, Owner>) -> Result<(), String> {
    for (file, owner) in owners {
        let expected = Said::of(owner, file);
        if let Some(at) = expected.without_pixels() {
            return Err([
                file,
                " holds a texture with no pixels at ",
                at,
                "; saving would keep it empty, so nothing was proposed",
            ]
            .concat());
        }
        let uid = header_uid(file);
        let (resource, scene) = match owner {
            Owner::Scene(root) => {
                let mut packed = PackedScene::new_gd();
                if packed.pack(root) != Error::OK {
                    return Err([file, " cannot be packed"].concat());
                }
                (packed.upcast::<Resource>(), true)
            }
            Owner::Resource(resource) => (resource.clone(), false),
        };
        let saved = ResourceSaver::singleton()
            .save_ex(&resource)
            .path(file.as_str())
            .done();
        if saved != Error::OK {
            return Err([file, " cannot be saved"].concat());
        }
        let again = on_disk(file, scene)?;
        let kept = uid.is_none_or(|uid| keep_uid(file, &uid));
        let lost = expected.differs(&again);
        let lost = lost.or_else(|| (!kept).then(|| String::from("its uid")));
        if let Some(what) = lost {
            return Err([
                file,
                " does not say the same when it is read again: ",
                &what,
                "; nothing was proposed",
            ]
            .concat());
        }
    }
    Ok(())
}
