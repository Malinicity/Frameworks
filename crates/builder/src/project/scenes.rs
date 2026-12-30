//! The scenes and resources of a project: what each holds and of which class.

mod named;

use super::files::{place, project_files};
use super::imported::imported;
use super::text::{Section, Text, called, unquoted};
use crate::paths;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The largest scene or resource text that is read, by every reader of one: a scene carries
/// its models and textures.
pub const LARGEST_SCENE: u64 = 256 << 20;
/// How many scenes inside one another are followed.
const DEPTH: usize = 32;

/// What a node of a scene is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Of {
    Class(String),
    /// The root of another scene, by where it is.
    Scene(String),
    /// A node of a scene this one is made of.
    Within,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Node {
    /// From the root, which is `.`.
    pub path: String,
    pub of: Of,
    pub script: Option<String>,
    /// Its place among the sections of the text.
    pub section: usize,
}

/// A file of another resource that one uses.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Outer {
    uid: String,
    place: String,
}

#[derive(Debug)]
pub(super) struct File {
    pub path: PathBuf,
    /// What the engine calls it.
    pub place: String,
    pub uid: String,
    /// The class of the resource, or nothing for a scene.
    pub class: Option<String>,
    pub text: Text,
    pub nodes: Vec<Node>,
    outer: BTreeMap<String, Outer>,
}

/// The class of something in a scene, and the script on it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Held {
    pub class: String,
    /// Where its script is.
    pub script: Option<String>,
}

/// How a scene writes one of its nodes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Origin {
    /// Whole, in this scene.
    Here,
    /// In this scene, as an instance of the scene at this `res://` path. On the root, that is
    /// the scene it inherits.
    Instance(String),
    /// In a scene this one instances; this one at most changes it.
    Within,
    /// In the scene at this `res://` path, which this one inherits; this one at most changes it.
    Inherited(String),
}

/// One node of a scene.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SceneNode {
    /// From the root, which is `.`.
    pub path: String,
    /// Nothing where the file it comes from could not be read.
    pub held: Option<Held>,
    pub origin: Origin,
}

/// A scene or resource of the project.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Asset {
    /// What the engine calls the file.
    pub path: String,
    /// Empty when it has none.
    pub uid: String,
    /// The class of the resource.
    pub class: String,
    /// The nodes, the root first, for a scene.
    pub nodes: Vec<SceneNode>,
}

/// The scenes and resources of a project, as they were when they were read.
#[derive(Debug, Default)]
pub struct Scenes {
    pub(super) files: Vec<File>,
    /// The imported models, which a scene instances like another scene.
    models: Vec<Asset>,
    /// Files kept in a form that is not text.
    pub(super) binary: Vec<String>,
    /// Files that could not be read, with the reason.
    pub(super) broken: Vec<(String, String)>,
}

fn node(
    text: &Text,
    section: &Section,
    at: usize,
    outer: &BTreeMap<String, Outer>,
) -> Option<Node> {
    let name = text.named(section, "name")?;
    let path = match text.named(section, "parent").as_deref() {
        None => String::from("."),
        Some(".") => name,
        Some(parent) => [parent, "/", &name].concat(),
    };
    let used = |value: &str| {
        let id = unquoted(called(value, "ExtResource")?)?;
        outer.get(&id).map(|held| held.place.clone())
    };
    let attribute = |key: &str| Some(text.at(&text.attribute(section, key)?.value));
    let of = if let Some(class) = text.named(section, "type") {
        Of::Class(class)
    } else if let Some(scene) = attribute("instance") {
        // One whose file is not listed leads nowhere.
        Of::Scene(used(scene).into_iter().collect())
    } else if let Some(scene) = text.named(section, "instance_placeholder") {
        Of::Scene(scene)
    } else {
        Of::Within
    };
    Some(Node {
        path,
        of,
        script: text.value(section, "script").and_then(used),
        section: at,
    })
}

/// Whether `text` is a scene or a resource as the engine writes them.
pub fn is_scene(text: &str) -> bool {
    Text::read(text.into()).is_ok_and(|text| {
        let mut tags = text.sections.iter().map(|section| text.tag(section));
        tags.any(|tag| matches!(tag, "gd_scene" | "gd_resource"))
    })
}

impl File {
    fn read(path: PathBuf, place: String, source: String) -> Result<Self, usize> {
        let text = Text::read(source).map_err(|broken| broken.0)?;
        let mut outer = BTreeMap::new();
        let mut nodes = Vec::new();
        let (mut uid, mut class) = (String::new(), None);
        for (at, section) in text.sections.iter().enumerate() {
            let named = |key: &str| text.named(section, key).into_iter().collect();
            match text.tag(section) {
                "gd_scene" => uid = named("uid"),
                "gd_resource" => {
                    uid = named("uid");
                    class = Some(named("type"));
                }
                "ext_resource" => {
                    let held = Outer {
                        uid: named("uid"),
                        place: named("path"),
                    };
                    outer.insert(named("id"), held);
                }
                "node" => nodes.extend(node(&text, section, at, &outer)),
                _ => {}
            }
        }
        Ok(Self {
            path,
            place,
            uid,
            class,
            text,
            nodes,
            outer,
        })
    }
}

/// The part of `path` after the node at `whole`, when it is under it.
fn below<'p>(path: &'p str, whole: &str) -> Option<&'p str> {
    match (path, whole) {
        _ if path == whole => Some("."),
        (_, ".") => Some(path),
        _ => path.strip_prefix(whole)?.strip_prefix('/'),
    }
}

impl Scenes {
    /// Read every scene and resource of the project in `root`.
    pub fn read(root: &Path, cancel: &AtomicBool) -> io::Result<Self> {
        let mut scenes = Self::default();
        for path in project_files(root, &["tscn", "tres"], cancel)? {
            if cancel.load(Ordering::Acquire) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let name = place(root, &path);
            let read = match paths::read(&path, LARGEST_SCENE) {
                Ok(Some(bytes)) => String::from_utf8(bytes).map_err(|_| String::from("not text")),
                Ok(None) => Err(String::from("it went while the project was read")),
                Err(error) => Err(error.to_string()),
            };
            let file = read.and_then(|source| {
                File::read(path, name.clone(), source).map_err(|line| {
                    ["line ", &line.to_string(), " is not one Godot writes"].concat()
                })
            });
            match file {
                Ok(file) => scenes.files.push(file),
                Err(why) => scenes.broken.push((name, why)),
            }
        }
        let binary = project_files(root, &["scn", "res"], cancel)?;
        scenes.binary = binary.iter().map(|path| place(root, path)).collect();
        let records = imported(root, cancel)?.into_iter();
        scenes.models = records.filter(|held| !held.nodes.is_empty()).collect();
        scenes.follow();
        Ok(scenes)
    }

    /// Name what each file uses by where it is now: the identity of a file
    /// says more than the path it was at.
    fn follow(&mut self) {
        let files = self.files.iter().map(|file| (&file.uid, &file.place));
        let models = self.models.iter().map(|held| (&held.uid, &held.path));
        let known = files.chain(models).filter(|(uid, _)| !uid.is_empty());
        let known: BTreeMap<String, String> = known
            .map(|(uid, place)| (uid.clone(), place.clone()))
            .collect();
        for file in &mut self.files {
            let mut moved = BTreeMap::new();
            for held in file.outer.values_mut() {
                if let Some(now) = known.get(&held.uid).filter(|now| **now != held.place) {
                    moved.insert(held.place.clone(), now.clone());
                    held.place.clone_from(now);
                }
            }
            for node in &mut file.nodes {
                if let Of::Scene(place) = &mut node.of
                    && let Some(now) = moved.get(place)
                {
                    place.clone_from(now);
                }
            }
        }
    }

    pub(super) fn file(&self, place: &str) -> Option<&File> {
        self.files.iter().find(|file| file.place == place)
    }

    /// What the node at `path` of `file` is, through the scenes it is made of.
    pub(super) fn held(&self, file: &File, path: &str) -> Option<Held> {
        self.held_within(file, path, DEPTH)
    }

    fn held_within(&self, file: &File, path: &str, depth: usize) -> Option<Held> {
        let depth = depth.checked_sub(1)?;
        let own = file.nodes.iter().find(|node| node.path == path);
        let found = match own.map(|node| &node.of) {
            Some(Of::Class(class)) => Held {
                class: class.clone(),
                script: None,
            },
            Some(Of::Scene(place)) => self.instanced(place, ".", depth)?,
            // It comes with the nearest scene above it that has it.
            Some(Of::Within) | None => file.nodes.iter().rev().find_map(|node| {
                let Of::Scene(place) = &node.of else {
                    return None;
                };
                let rest = below(path, &node.path).filter(|rest| *rest != ".")?;
                self.instanced(place, rest, depth)
            })?,
        };
        let script = own.and_then(|node| node.script.clone());
        Some(Held {
            script: script.or(found.script),
            ..found
        })
    }

    /// What the node at `path` is in the scene or model at `place`. Of a model,
    /// its record says only what the root is.
    fn instanced(&self, place: &str, path: &str, depth: usize) -> Option<Held> {
        if let Some(file) = self.file(place) {
            return self.held_within(file, path, depth);
        }
        let model = self.models.iter().find(|held| held.path == place)?;
        model
            .nodes
            .iter()
            .find(|node| node.path == path)?
            .held
            .clone()
    }

    /// Files that could not be read, with the reason.
    pub fn broken(&self) -> &[(String, String)] {
        &self.broken
    }

    /// Whether the project has files kept in a form that is not text.
    pub fn has_binary(&self) -> bool {
        !self.binary.is_empty()
    }

    /// The scenes and resources, for who chooses one.
    pub fn assets(&self) -> Vec<Asset> {
        let each = self.files.iter().map(|file| Asset {
            path: file.place.clone(),
            uid: file.uid.clone(),
            class: match &file.class {
                Some(class) => class.clone(),
                None => String::from("PackedScene"),
            },
            nodes: self.nodes_of(file),
        });
        each.collect()
    }

    /// The paths of the nodes `file` has of itself and of what it inherits, the root first and
    /// the inherited before its own, as the engine's tree has them.
    fn listed<'f>(&'f self, file: &'f File, depth: usize) -> Vec<&'f str> {
        let own = file.nodes.iter().map(|node| node.path.as_str());
        let base = depth.checked_sub(1).zip(self.base(file));
        let Some((depth, base)) = base else {
            return own.collect();
        };
        let mut paths = self.listed(base, depth);
        // The root of the base is this one's own.
        paths.retain(|path| *path != ".");
        let inherited: BTreeSet<&str> = paths.iter().copied().collect();
        let (root, own): (Vec<_>, Vec<_>) = own.partition(|path| *path == ".");
        let own = own.into_iter().filter(|path| !inherited.contains(path));
        root.into_iter().chain(paths).chain(own).collect()
    }

    /// The scene `file` inherits: the one its root is an instance of.
    fn base(&self, file: &File) -> Option<&File> {
        let root = file.nodes.iter().find(|node| node.path == ".")?;
        match &root.of {
            Of::Scene(place) => self.file(place),
            Of::Class(_) | Of::Within => None,
        }
    }

    fn nodes_of(&self, file: &File) -> Vec<SceneNode> {
        let base = self.base(file);
        let inherited: BTreeSet<&str> = base.map_or_else(BTreeSet::new, |base| {
            self.listed(base, DEPTH).into_iter().collect()
        });
        let each = self.listed(file, DEPTH).into_iter().map(|path| {
            let own = file.nodes.iter().find(|node| node.path == path);
            let from = base.filter(|_| path != "." && inherited.contains(path));
            let origin = match (from, own.map(|node| &node.of)) {
                (Some(base), _) => Origin::Inherited(base.place.clone()),
                (None, Some(Of::Class(_))) => Origin::Here,
                (None, Some(Of::Scene(place))) => Origin::Instance(place.clone()),
                (None, Some(Of::Within) | None) => Origin::Within,
            };
            SceneNode {
                path: path.to_owned(),
                held: self.held(file, path),
                origin,
            }
        });
        each.collect()
    }

    /// The files that have an instance of the class `name`, with how many.
    pub fn using(&self, name: &str) -> Vec<(String, usize)> {
        let counted = self.files.iter().map(|file| {
            let nodes = file.nodes.iter().filter(|node| {
                let held = self.held(file, &node.path);
                held.is_some_and(|held| held.class == name)
            });
            let text = &file.text;
            let inner = text.sections.iter().filter(|section| {
                matches!(text.tag(section), "sub_resource" | "gd_resource")
                    && text.named(section, "type").as_deref() == Some(name)
            });
            (file.place.clone(), nodes.count() + inner.count())
        });
        counted.filter(|(_, count)| *count > 0).collect()
    }
}
