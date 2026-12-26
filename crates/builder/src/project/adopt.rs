//! What a project of the engine holds, read as data to decide whether Frameworks can adopt it.
//! Nothing is written, no engine runs and no extension is loaded. Paths are kept as the engine
//! names them.

use super::files::{place, project_files};
use super::scenes::{File, Of, Scenes};
use super::settings::{actions_from, key_of, read};
use super::text::{Text, listed, unquoted};
use crate::legacy::{self, Leftover};
use crate::paths;
use std::fmt;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(test)]
mod tests;

const SETTINGS: &str = "project.godot";
const APPLICATION: &str = "application";
/// The engine version Frameworks works with, as a project declares it.
const VERSION: &str = "4.8";
/// How many layers each kind of physics has.
const LAYERS: u8 = 32;

/// Why there is no report: without it a project is not adopted.
#[derive(Debug)]
pub enum AdoptError {
    /// The folder has no `project.godot`.
    NoProject,
    /// `project.godot` is there and cannot be read.
    Settings(io::Error),
    /// The folder cannot be looked through.
    Inventory(io::Error),
    Cancelled,
}

impl fmt::Display for AdoptError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (what, error) = match self {
            Self::NoProject => return out.write_str("The folder has no project.godot"),
            Self::Cancelled => return out.write_str("The inspection was cancelled"),
            Self::Settings(error) => ("project.godot cannot be read: ", error),
            Self::Inventory(error) => ("The project cannot be looked through: ", error),
        };
        out.write_str(what)?;
        fmt::Display::fmt(error, out)
    }
}

impl std::error::Error for AdoptError {}

/// The engine version the features of a project name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DeclaredVersion {
    Supported,
    Other(String),
    Unknown,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Autoload {
    pub name: String,
    pub path: String,
    /// Whether the engine makes it a global name, the `*` before the path.
    pub singleton: bool,
}

/// A named physics layer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Layer {
    /// From 1 to 32.
    pub number: u8,
    pub name: String,
}

/// What the `script` of a node leads to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScriptLink {
    File {
        path: String,
        /// Whether its name is that of a script of the engine's languages.
        script: bool,
        /// Whether a plain file is there, inside the project.
        present: bool,
    },
    /// A value that leads to no file, such as a sub-resource or an unknown id, as written.
    Opaque(String),
}

/// A node of a scene that has a script.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScriptUse {
    pub scene: String,
    /// From the root, which is `.`.
    pub node: String,
    /// The type the node declares itself; nothing for an instance or an override of one.
    pub class: Option<String>,
    pub link: ScriptLink,
    /// Whether it comes with an instanced scene and the node does not set it.
    pub inherited: bool,
}

/// Something of the project that could not be read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Problem {
    /// A scene or resource, so what the report says of them is partial.
    Unread { path: String, why: String },
    /// A setting that is not in the form Godot writes it, as `section/key`.
    Setting { key: String, line: usize },
}

/// One reading of a project, as it was then.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AdoptionReport {
    name: String,
    features: Vec<String>,
    version: DeclaredVersion,
    main_scene: Option<String>,
    actions: Vec<String>,
    autoloads: Vec<Autoload>,
    layers_2d: Vec<Layer>,
    layers_3d: Vec<Layer>,
    extensions: Vec<String>,
    scenes: Vec<String>,
    binary_scenes: Vec<String>,
    resources: Vec<String>,
    scripts: Vec<ScriptUse>,
    leftovers: Vec<Leftover>,
    problems: Vec<Problem>,
}

/// The value of `key` in the section `tag` as `form` reads it. One it does not read is told.
fn setting<T>(
    text: &Text,
    (tag, key): (&str, &str),
    form: impl Fn(&str) -> Option<T>,
    problems: &mut Vec<Problem>,
) -> Option<T> {
    let span = text.span(text.section(tag)?, key)?;
    let held = form(text.at(&span));
    if held.is_none() {
        problems.push(Problem::Setting {
            key: [tag, "/", key].concat(),
            line: text.line(&span),
        });
    }
    held
}

/// Whether `text` is a version number, such as `4.8`.
pub(super) fn numbered(text: &str) -> bool {
    text.contains('.') && text.split('.').all(|part| part.parse::<u32>().is_ok())
}

fn declared(features: &[String]) -> DeclaredVersion {
    match features.iter().find(|held| numbered(held)) {
        Some(held) if held == VERSION => DeclaredVersion::Supported,
        Some(held) => DeclaredVersion::Other(held.clone()),
        None => DeclaredVersion::Unknown,
    }
}

fn autoloads(text: &Text, scenes: &Scenes, problems: &mut Vec<Problem>) -> Vec<Autoload> {
    let entries = text.section("autoload").into_iter();
    let mut found = Vec::new();
    for entry in entries.flat_map(|section| &section.entries) {
        let name = key_of(text, entry);
        let value: String = unquoted(text.at(&entry.value)).into_iter().collect();
        let (singleton, path) = match value.strip_prefix('*') {
            Some(path) => (true, path),
            None => (false, value.as_str()),
        };
        if path.is_empty() {
            problems.push(Problem::Setting {
                key: ["autoload/", &name].concat(),
                line: text.line(&entry.value),
            });
            continue;
        }
        found.push(Autoload {
            name,
            path: resolved(scenes, path.to_owned()),
            singleton,
        });
    }
    found
}

fn layers(text: &Text, dimension: &str, problems: &mut Vec<Problem>) -> Vec<Layer> {
    let each = (1..=LAYERS).filter_map(|number| {
        let key = [dimension, "_physics/layer_", &number.to_string()].concat();
        let name = setting(text, ("layer_names", &key), unquoted, problems)?;
        (!name.is_empty()).then_some(Layer { number, name })
    });
    each.collect()
}

/// Where the file `named` by its identity is, when exactly one says it has it.
fn resolved(scenes: &Scenes, named: String) -> String {
    if !named.starts_with("uid://") {
        return named;
    }
    let mut held = scenes.files.iter().filter(|file| file.uid == named);
    match (held.next(), held.next()) {
        (Some(file), None) => file.place.clone(),
        _ => named,
    }
}

fn linked(root: &Path, path: &str) -> ScriptLink {
    // Godot reads a `\` of a `res://` path as `/`.
    let present = path.strip_prefix("res://").is_some_and(|inside| {
        paths::contained(root, &inside.replace('\\', "/")).is_ok_and(|file| file.is_file())
    });
    ScriptLink::File {
        path: path.to_owned(),
        script: legacy::is_program(path),
        present,
    }
}

/// The nodes `file` declares that have a script. Only an instance, or an override inside one,
/// is followed into the scene it is made of.
fn scripted(root: &Path, scenes: &Scenes, file: &File, found: &mut Vec<ScriptUse>) {
    for node in &file.nodes {
        let section = file.text.sections.get(node.section);
        let written = section.and_then(|section| file.text.value(section, "script"));
        let own = node.script.as_deref().filter(|path| !path.is_empty());
        let (link, inherited) = match (written, own) {
            (Some("null"), _) => continue,
            (_, Some(path)) => (linked(root, path), false),
            (Some(value), None) => (ScriptLink::Opaque(value.to_owned()), false),
            (None, None) if matches!(node.of, Of::Class(_)) => continue,
            (None, None) => {
                let held = scenes.held(file, &node.path);
                let path = held.and_then(|held| held.script);
                match path.filter(|path| !path.is_empty()) {
                    Some(path) => (linked(root, &path), true),
                    None => continue,
                }
            }
        };
        let class = match &node.of {
            Of::Class(class) => Some(class.clone()),
            Of::Scene(_) | Of::Within => None,
        };
        found.push(ScriptUse {
            scene: file.place.clone(),
            node: node.path.clone(),
            class,
            link,
            inherited,
        });
    }
}

/// Whether the file at `place` has the `extension`, whatever the case.
fn ends(place: &str, extension: &str) -> bool {
    place
        .rsplit_once('.')
        .is_some_and(|(_, held)| held.eq_ignore_ascii_case(extension))
}

fn listing(error: io::Error) -> AdoptError {
    match error.kind() {
        io::ErrorKind::Interrupted => AdoptError::Cancelled,
        _ => AdoptError::Inventory(error),
    }
}

fn going(cancel: &AtomicBool) -> Result<(), AdoptError> {
    if cancel.load(Ordering::Acquire) {
        return Err(AdoptError::Cancelled);
    }
    Ok(())
}

impl AdoptionReport {
    /// Read the project in `root`. It takes a while, so it is not for the thread of the window.
    pub fn inspect(root: &Path, cancel: &AtomicBool) -> Result<Self, AdoptError> {
        going(cancel)?;
        let text = read(&root.join(SETTINGS)).map_err(AdoptError::Settings)?;
        let text = text.ok_or(AdoptError::NoProject)?;
        let scenes = Scenes::read(root, cancel).map_err(listing)?;
        let mut problems = Vec::new();
        let application = |key| (APPLICATION, key);
        let name = setting(&text, application("config/name"), unquoted, &mut problems);
        let name = match name.filter(|name| !name.trim().is_empty()) {
            Some(name) => name,
            None => {
                let folder = root.file_name().into_iter();
                folder.map(|name| name.to_string_lossy()).collect()
            }
        };
        let features = application("config/features");
        let features = setting(&text, features, listed, &mut problems);
        let features: Vec<String> = features.into_iter().flatten().collect();
        let main_scene = application("run/main_scene");
        let main_scene = setting(&text, main_scene, unquoted, &mut problems)
            .filter(|scene| !scene.is_empty())
            .map(|scene| resolved(&scenes, scene));
        let autoloads = autoloads(&text, &scenes, &mut problems);
        let layers_2d = layers(&text, "2d", &mut problems);
        let layers_3d = layers(&text, "3d", &mut problems);

        let (mut listed_scenes, mut resources, mut scripts) = (Vec::new(), Vec::new(), Vec::new());
        for file in &scenes.files {
            going(cancel)?;
            if ends(&file.place, "tscn") {
                listed_scenes.push(file.place.clone());
            } else {
                resources.push(file.place.clone());
            }
            scripted(root, &scenes, file, &mut scripts);
        }
        let (binary_scenes, binary): (Vec<_>, Vec<_>) = scenes
            .binary
            .iter()
            .cloned()
            .partition(|held| ends(held, "scn"));
        resources.extend(binary);
        let unread = scenes.broken().iter().map(|(path, why)| Problem::Unread {
            path: path.clone(),
            why: why.clone(),
        });
        problems.extend(unread);

        going(cancel)?;
        let extensions = project_files(root, &["gdextension"], cancel).map_err(listing)?;
        let extensions = extensions.iter().map(|path| place(root, path)).collect();
        let leftovers = legacy::scan(root, cancel).map_err(listing)?;
        going(cancel)?;
        Ok(Self {
            name,
            version: declared(&features),
            features,
            main_scene,
            actions: actions_from(&text),
            autoloads,
            layers_2d,
            layers_3d,
            extensions,
            scenes: listed_scenes,
            binary_scenes,
            resources,
            scripts,
            leftovers,
            problems,
        })
    }

    /// `config/name`, or the name of the folder.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn features(&self) -> &[String] {
        &self.features
    }

    pub fn version(&self) -> &DeclaredVersion {
        &self.version
    }

    /// Where the main scene is, or its `uid://` when no one file has it.
    pub fn main_scene(&self) -> Option<&str> {
        self.main_scene.as_deref()
    }

    pub fn actions(&self) -> &[String] {
        &self.actions
    }

    pub fn autoloads(&self) -> &[Autoload] {
        &self.autoloads
    }

    pub fn layers_2d(&self) -> &[Layer] {
        &self.layers_2d
    }

    pub fn layers_3d(&self) -> &[Layer] {
        &self.layers_3d
    }

    /// The `.gdextension` descriptors.
    pub fn extensions(&self) -> &[String] {
        &self.extensions
    }

    /// The `.tscn` files that were read.
    pub fn scenes(&self) -> &[String] {
        &self.scenes
    }

    /// The `.scn` files, which are not looked into.
    pub fn binary_scenes(&self) -> &[String] {
        &self.binary_scenes
    }

    /// The `.tres` files that were read, then the `.res` ones, which are not looked into.
    pub fn resources(&self) -> &[String] {
        &self.resources
    }

    pub fn scripts(&self) -> &[ScriptUse] {
        &self.scripts
    }

    /// What Frameworks does not run, as the admission of a project tells it.
    pub fn leftovers(&self) -> &[Leftover] {
        &self.leftovers
    }

    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// Whether some scene or resource is not covered: unread or binary.
    pub fn partial(&self) -> bool {
        let unread = |held: &Problem| matches!(held, Problem::Unread { .. });
        self.problems.iter().any(unread)
            || !self.binary_scenes.is_empty()
            || self.resources.iter().any(|held| ends(held, "res"))
    }
}
