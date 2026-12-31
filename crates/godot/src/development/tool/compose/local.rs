//! Carrying an instanced asset inside the scene, as the engine's Make Local followed by Make
//! Unique (Recursive): the nodes of the instance become nodes of this scene, and every resource
//! they use is kept inside it, so that the scene no longer needs the files they were imported
//! from. Scripts stay references.
//!
//! An instance of a scene of the project is taken too, as the engine's Make Local, Unity's Unpack
//! and Unreal's Break Level Instance take one: a detached copy the user asks for, with its
//! connections. The scene it came from and the resource files of the project stay as they are.

use super::super::{instance_as, place};
use super::act::{authored, text};
use super::{Scene, Stop, refuse};
use godot::classes::image::Format;
use godot::classes::packed_scene::GenEditState;
use godot::classes::portable_compressed_texture_2d::CompressionMode;
use godot::classes::{
    FileAccess, Image, ImageTexture, Node, PackedScene, PortableCompressedTexture2D, Resource,
    Script, Texture2D,
};
use godot::prelude::*;
use godot::register::info::PropertyUsageFlags;

/// The file a resource is of or inside, empty for one that is of none.
pub(super) fn file_of(resource: &Gd<Resource>) -> String {
    let path = resource.get_path().to_string();
    path.split_once("::")
        .map_or(path.clone(), |(file, _)| file.to_owned())
}

/// The path of a resource that is a file of the project: not one a scene holds, nor one of the
/// engine's cache.
pub(super) fn file_of_own(resource: &Gd<Resource>) -> Option<String> {
    let path = resource.get_path().to_string();
    let own = !path.is_empty() && !path.contains("::") && !path.starts_with("res://.godot/");
    own.then_some(path)
}

/// Whether the engine made what is in `file` from a source it imports.
pub(super) fn imported(file: &str) -> bool {
    file.starts_with("res://.godot/") || FileAccess::file_exists(&[file, ".import"].concat())
}

/// The pixels of a texture as a scene is to hold them: compressed without loss, or as they are
/// where the graphics card reads them compressed already or a channel has more than eight bits.
pub(super) fn pixels(image: &Gd<Image>) -> Option<Gd<Texture2D>> {
    let format = image.get_format();
    let eight = [Format::L8, Format::LA8, Format::RGB8, Format::RGBA8].contains(&format);
    if !eight {
        return ImageTexture::create_from_image(image).map(Gd::upcast);
    }
    let mut made = PortableCompressedTexture2D::new_gd();
    made.create_from_image(image, CompressionMode::LOSSLESS);
    (made.get_width() > 0).then(|| made.upcast())
}

/// What was already carried inside: each resource beside what stands for it in the scene.
pub(super) struct Carried<'s> {
    scene: &'s str,
    held: Vec<(Gd<Resource>, Gd<Resource>)>,
    /// Whether a file the engine imports stays a reference, and only what is inside one is
    /// carried.
    files_stay: bool,
}

impl<'s> Carried<'s> {
    /// Nothing carried yet into the scene saved as `scene`.
    pub(super) fn into_scene(scene: &'s str) -> Self {
        Self {
            scene,
            held: Vec::new(),
            files_stay: false,
        }
    }

    /// The same, leaving a reference to every file of the project, imported or not.
    pub(super) fn keeping_files(scene: &'s str) -> Self {
        Self {
            files_stay: true,
            ..Self::into_scene(scene)
        }
    }

    /// The names of what an object writes to its file.
    pub(super) fn written(object: &Variant) -> Vec<String> {
        let list = object.call("get_property_list", &[]);
        let size = list.call("size", &[]).try_to::<i64>();
        let stored = PropertyUsageFlags::STORAGE.ord() as i64;
        (0..size.into_iter().sum::<i64>())
            .filter_map(|index| {
                let item = list.call("get", &[index.to_variant()]);
                let usage = item.call("get", &["usage".to_variant()]);
                let usage = usage.try_to::<i64>().ok()?;
                (usage & stored != 0).then(|| {
                    item.call("get", &["name".to_variant()])
                        .stringify()
                        .to_string()
                })
            })
            .collect()
    }

    /// Keep inside the scene everything an object writes.
    fn properties(&mut self, object: &Variant) -> Result<(), Stop> {
        self.named(object, Self::written(object))
    }

    /// Keep inside the scene what the named properties of an object hold.
    pub(super) fn named(
        &mut self,
        object: &Variant,
        names: impl IntoIterator<Item = String>,
    ) -> Result<(), Stop> {
        for name in names {
            let name = name.to_variant();
            let value = object.call("get", std::slice::from_ref(&name));
            if let Some(local) = self.value(&value)? {
                object.call("set", &[name, local]);
            }
        }
        Ok(())
    }

    /// What takes the place of `value`, when something in it is of a file.
    fn value(&mut self, value: &Variant) -> Result<Option<Variant>, Stop> {
        match value.get_type() {
            VariantType::OBJECT => {
                let Ok(resource) = value.try_to::<Gd<Resource>>() else {
                    return Ok(None);
                };
                let local = self.resource(&resource)?;
                Ok((local != resource).then(|| local.to_variant()))
            }
            VariantType::ARRAY => {
                let size = value.call("size", &[]).try_to::<i64>();
                let keys = (0..size.into_iter().sum::<i64>()).map(|index| index.to_variant());
                self.items(value, keys.collect())
            }
            VariantType::DICTIONARY => {
                let keys = value.call("keys", &[]);
                let size = keys.call("size", &[]).try_to::<i64>();
                let keys = (0..size.into_iter().sum::<i64>())
                    .map(|index| keys.call("get", &[index.to_variant()]));
                self.items(value, keys.collect())
            }
            _ => Ok(None),
        }
    }

    /// A copy of a list or a dictionary with its items replaced: the one read may belong to
    /// the resource of the file.
    fn items(&mut self, held: &Variant, keys: Vec<Variant>) -> Result<Option<Variant>, Stop> {
        let mut copy = None;
        for key in keys {
            let item = held.call("get", std::slice::from_ref(&key));
            if let Some(local) = self.value(&item)? {
                let copy = copy.get_or_insert_with(|| held.call("duplicate", &[]));
                copy.call("set", &[key, local]);
            }
        }
        Ok(copy)
    }

    pub(super) fn resource(&mut self, held: &Gd<Resource>) -> Result<Gd<Resource>, Stop> {
        let known = self
            .held
            .iter()
            .find(|(from, local)| from == held || local == held);
        if let Some((_, local)) = known {
            return Ok(local.clone());
        }
        let file = file_of(held);
        // A file of the project that nothing imported, and an imported one where those stay, is
        // the one home of its resource: a copy would be a second one. One inside another scene
        // is written in this one either way.
        let own_file = file_of_own(held).is_some();
        let stays = own_file && (self.files_stay || !imported(&file));
        // Code and whole scenes are not carried; an imported one would keep its source needed.
        if held.clone().try_cast::<Script>().is_ok()
            || held.clone().try_cast::<PackedScene>().is_ok()
        {
            if imported(&file) && !(self.files_stay && own_file) {
                return Err(refuse("imported", "path", &file));
            }
            return Ok(held.clone());
        }
        if stays && !file.is_empty() && file != self.scene {
            return Ok(held.clone());
        }
        self.inside(held, &file)
    }

    /// Copy the resource of an imported file that a property is asked to keep: that file is
    /// carried even where the files of the project it uses stay references.
    pub(super) fn taken(&mut self, held: &Gd<Resource>) -> Result<Gd<Resource>, Stop> {
        let file = file_of(held);
        if held.clone().try_cast::<Script>().is_ok()
            || held.clone().try_cast::<PackedScene>().is_ok()
        {
            return Err(refuse("imported", "path", &file));
        }
        self.inside(held, &file)
    }

    /// What stands in the scene for `held`, of `file`, and for everything it uses.
    fn inside(&mut self, held: &Gd<Resource>, file: &str) -> Result<Gd<Resource>, Stop> {
        let local = if file.is_empty() || file == self.scene {
            held.clone()
        } else {
            self.copy(held, file)?
        };
        self.held.push((held.clone(), local.clone()));
        // A texture of pixels holds no other resource of a file.
        if !local.is_class("ImageTexture") && !local.is_class("PortableCompressedTexture2D") {
            self.properties(&local.to_variant())?;
        }
        Ok(local)
    }

    fn copy(&mut self, held: &Gd<Resource>, file: &str) -> Result<Gd<Resource>, Stop> {
        let failed = |why: &str| Stop::Failed(["tool: ", file, why].concat());
        let class = held.get_class().to_string();
        // An imported texture names a file of the engine's cache: its pixels are what is kept,
        // as are those of one embedded uncompressed. One that already holds them compressed is
        // copied as it is.
        if class.starts_with("Compressed") || class == "ImageTexture" {
            let texture = held.clone().try_cast::<Texture2D>();
            let texture = texture.map_err(|_| refuse("imported", "path", file))?;
            let image = texture.get_image();
            let image = image.ok_or_else(|| failed(" gives no image of its texture"))?;
            let mut made =
                pixels(&image).ok_or_else(|| failed(" holds a texture that cannot be kept"))?;
            made.set_name(&texture.get_name());
            return Ok(made.upcast());
        }
        let copy = held.duplicate_resource_ex().done_or_null();
        let copy = copy.ok_or_else(|| failed(" cannot be copied"))?;
        mend(&held.to_variant(), &copy.to_variant(), &mut Vec::new());
        Ok(copy)
    }
}

/// The engine's duplicate gives a compressed texture its pixels and then sets
/// `keep_compressed_buffer`, which drops them: they are given again to each one that was
/// duplicated in `copy`, of what `from` holds.
pub(super) fn mend(from: &Variant, copy: &Variant, seen: &mut Vec<InstanceId>) {
    let item = |held: &Variant, key: &Variant| held.call("get", std::slice::from_ref(key));
    match from.get_type() {
        VariantType::ARRAY => {
            let size = from.call("size", &[]).try_to::<i64>();
            for index in 0..size.into_iter().sum::<i64>() {
                let index = index.to_variant();
                mend(&item(from, &index), &item(copy, &index), seen);
            }
        }
        VariantType::DICTIONARY => {
            let keys = from.call("keys", &[]);
            let size = keys.call("size", &[]).try_to::<i64>();
            for index in 0..size.into_iter().sum::<i64>() {
                let key = item(&keys, &index.to_variant());
                mend(&item(from, &key), &item(copy, &key), seen);
            }
        }
        VariantType::OBJECT => {
            let (Ok(from), Ok(mut copy)) =
                (from.try_to::<Gd<Resource>>(), copy.try_to::<Gd<Resource>>())
            else {
                return;
            };
            if from == copy || seen.contains(&from.instance_id()) {
                return;
            }
            seen.push(from.instance_id());
            if from.is_class("PortableCompressedTexture2D") {
                // In this order: the first would drop the pixels given before it.
                for name in ["keep_compressed_buffer", "_data", "size_override"] {
                    copy.set(name, &from.get(name));
                }
                return;
            }
            for name in Carried::written(&from.to_variant()) {
                mend(&from.get(name.as_str()), &copy.get(name.as_str()), seen);
            }
        }
        _ => {}
    }
}

/// What a property gives another one. A resource inside another file cannot be named from this
/// scene, which would be saved with it whole, so the scene is given a copy of its own.
pub(super) fn kept(scene: &Scene, value: Variant) -> Result<Variant, Stop> {
    let resource = value.try_to::<Gd<Resource>>().ok();
    let inside = resource.filter(|held| {
        let path = held.get_path().to_string();
        path.contains("::") && file_of(held) != scene.path
    });
    match inside {
        Some(held) => Ok(Carried::into_scene(&scene.path)
            .resource(&held)?
            .to_variant()),
        None => Ok(value),
    }
}

/// Every node under `node`, itself first.
pub(super) fn under(node: &Gd<Node>, into: &mut Vec<Gd<Node>>) {
    into.push(node.clone());
    for child in node.get_children().iter_shared() {
        under(&child, into);
    }
}

/// Make the nodes of an imported instance, and of the imported instances in it, nodes of the
/// scene: they are then written whole instead of naming the file. Gives back the places of the
/// nodes whose unique name another node of the scene has already, which the engine takes away.
fn localize(scene: &Scene, node: &Gd<Node>) -> Vec<String> {
    let mut lost = Vec::new();
    let mut all = Vec::new();
    under(node, &mut all);
    for mut instance in all.clone() {
        let file = instance.get_scene_file_path().to_string();
        if instance != *node && !imported(&file) {
            continue;
        }
        if file.is_empty() {
            continue;
        }
        for child in &mut all {
            if child.get_owner().as_ref() == Some(&instance) {
                let unique = child.is_unique_name_in_owner();
                child.set_owner(&scene.root);
                if unique && !child.is_unique_name_in_owner() {
                    lost.push(place(&scene.root, child));
                }
            }
        }
        instance.set_scene_file_path("");
    }
    lost
}

/// The mark the engine puts on a connection that came with an instanced scene.
const INHERITED: i64 = 32;

/// Whether an instance that stays one, at `source` or above it, has this connection in its own
/// scene, which then goes on saying it.
fn said_inside(
    node: &Gd<Node>,
    source: &Gd<Node>,
    signal: &StringName,
    callable: &Callable,
) -> Result<bool, Stop> {
    let target = callable.object();
    let target = target.and_then(|held| held.try_cast::<Node>().ok());
    let (Some(target), Some(method)) = (target, callable.method_name()) else {
        return Ok(false);
    };
    let mut above = Some(source.clone());
    while let Some(at) = above.filter(|at| at != node) {
        let file = at.get_scene_file_path().to_string();
        if !file.is_empty() && (at == target || at.is_ancestor_of(&target)) {
            let fresh = instance_as(&file, GenEditState::DISABLED)?;
            let from = fresh.get_node_or_null(&at.get_path_to(source));
            let to = fresh.get_node_or_null(&at.get_path_to(&target));
            let said = from.zip(to).is_some_and(|(from, to)| {
                from.is_connected(signal, &Callable::from_object_method(&to, &method))
            });
            fresh.free();
            if said {
                return Ok(true);
            }
        }
        above = at.get_parent();
    }
    Ok(false)
}

/// A connection that came with an instance is not saved by the scene around it: once the nodes are
/// this scene's, their connections are too, as in the engine's Make Local.
pub(super) fn adopt_connections(node: &Gd<Node>) -> Result<(), Stop> {
    let mut all = Vec::new();
    under(node, &mut all);
    for mut source in all {
        for held in source.get_signal_list().iter_shared() {
            let signal = held
                .get("name")
                .map(|name| StringName::from(&name.stringify()));
            let Some(signal) = signal else {
                continue;
            };
            for connection in source.get_signal_connection_list(&signal).iter_shared() {
                let flags = connection.get("flags");
                let flags = flags.and_then(|held| held.try_to::<i64>().ok());
                let callable = connection.get("callable");
                let callable = callable.and_then(|held| held.try_to::<Callable>().ok());
                let (Some(flags), Some(callable)) = (flags, callable) else {
                    continue;
                };
                if flags & INHERITED == 0 || said_inside(node, &source, &signal, &callable)? {
                    continue;
                }
                let ends = [signal.to_variant(), callable.to_variant()];
                source.call("disconnect", &ends);
                let [signal, callable] = ends;
                let flags = (flags & !INHERITED).to_variant();
                source.call("connect", &[signal, callable, flags]);
            }
        }
    }
    Ok(())
}

/// `["make_local", node]`.
pub(super) fn make(scene: &mut Scene, edit: &VarArray) -> Result<(), Stop> {
    let at = text(edit, 1)?;
    let node = authored(scene, &at)?;
    // The base says what this node is, and a scene that inherits it cannot unsay it.
    if scene.inherited.contains(&node.instance_id().to_i64()) {
        return Err(refuse("inherited", "node", &at));
    }
    let part = node.get_scene_file_path().to_string();
    if part.is_empty() || node == scene.root {
        return Err(refuse("not_a_scene", "scene", &at));
    }
    for held in localize(scene, &node) {
        let (before, after) = (String::from("true"), String::from("false"));
        scene.row(&held, "unique_name_in_owner", before, after);
    }
    adopt_connections(&node)?;
    let path = scene.path.clone();
    let mut carried = Carried::into_scene(&path);
    let mut all = Vec::new();
    under(&node, &mut all);
    let count = all.len();
    for (done, child) in all.into_iter().enumerate() {
        // What an instance of a scene of the project holds stays that scene's.
        if child == node || child.get_owner().as_ref() == Some(&scene.root) {
            carried.properties(&child.to_variant())?;
        }
        let (done, count) = ((done + 1).to_string(), count.to_string());
        super::progress(&[&at, ": ", &done, " of ", &count, " nodes made local"].concat());
    }
    scene.row(&at, "local", part, String::new());
    Ok(())
}
