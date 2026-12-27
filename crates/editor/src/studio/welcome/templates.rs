//! What a new project is made of: where it may be made and the bytes of its
//! five files. No file names anything of the machine that wrote it.

use super::publish::{Expected, Output, Plan};
use crate::storage::{StoreError, classify, manifest};
use crate::studio::build::project::same_file;
use crate::studio::project_settings::quoted;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The startup document, relative to the project.
pub(in crate::studio) const DOCUMENT: &str = "graphs/main.fwdoc";
const SCENE: &str = "scenes/main.tscn";
const PRESETS: &str = "export_presets.cfg";
const SETTINGS: &str = "project.godot";
/// Where the author puts pictures and sounds; made empty. Each folder is listed after the
/// one that holds it.
pub(in crate::studio) const ASSETS: [&str; 3] = ["assets", "assets/images", "assets/audio"];
/// The class of the scene root, under the name its build registers.
pub(in crate::studio) const CONTROLLER: &str = "MainController";

/// The outputs in the order they are published; the project file follows them.
pub(in crate::studio) const OUTPUTS: [&str; 4] = [DOCUMENT, SCENE, PRESETS, SETTINGS];

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ProjectTemplate {
    #[default]
    Blank2D,
    Blank3D,
}

impl ProjectTemplate {
    /// The engine class the controller extends.
    pub(in crate::studio) const fn base(self) -> &'static str {
        match self {
            Self::Blank2D => "Node2D",
            Self::Blank3D => "Node3D",
        }
    }

    const fn scene(self) -> &'static str {
        match self {
            Self::Blank2D => concat!(
                "[gd_scene format=3]\n",
                "\n",
                "[node name=\"Main\" type=\"MainController\"]\n",
                "\n",
                "[node name=\"Camera2D\" type=\"Camera2D\" parent=\".\"]\n",
                "enabled = true\n",
            ),
            Self::Blank3D => concat!(
                "[gd_scene format=3]\n",
                "\n",
                "[node name=\"Main\" type=\"MainController\"]\n",
                "\n",
                "[node name=\"Camera3D\" type=\"Camera3D\" parent=\".\"]\n",
                "transform = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 2, 6)\n",
                "current = true\n",
                "\n",
                "[node name=\"DirectionalLight3D\" type=\"DirectionalLight3D\" parent=\".\"]\n",
            ),
        }
    }
}

const EXPORT: &str = concat!(
    "[preset.0]\n",
    "name=\"Linux\"\n",
    "platform=\"Linux\"\n",
    "runnable=true\n",
    "export_filter=\"all_resources\"\n",
    "include_filter=\"\"\n",
    "exclude_filter=\"*.fwks,*.fwdoc,FRAMEWORKS_MIGRATION.md\"\n",
    "export_path=\"\"\n",
    "\n",
    "[preset.0.options]\n",
    "binary_format/architecture=\"x86_64\"\n",
    "binary_format/embed_pck=false\n",
    // The console wrapper Godot would add to an export is a shell script.
    "debug/export_console_wrapper=0\n",
);

/// The engine settings of a project called `name`.
fn settings(name: &str) -> String {
    let mut text = String::from("config_version=5\n\n[application]\nconfig/name=");
    text.push_str(&quoted(name));
    text.push_str("\nrun/main_scene=\"res://scenes/main.tscn\"\n");
    text.push_str("config/features=PackedStringArray(\"4.8\")\n");
    text
}

/// Why a project cannot be made with a name at a place.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Problem {
    NoName,
    Name,
    NoParent,
    Parent,
    NotFolder,
    Occupied,
    Private,
    Unreadable(StoreError),
}

impl Problem {
    pub const fn message(self) -> &'static str {
        match self {
            Self::NoName => "Enter a project name.",
            Self::Name => {
                "The name must be one folder name: not \".\" or \"..\", with no slash and no control character."
            }
            Self::NoParent => "Choose a parent location.",
            Self::Parent => "The parent location is not a folder that exists.",
            Self::NotFolder => "Something that is not a folder already has that name.",
            Self::Occupied => "That folder already has content. A new project needs it empty.",
            Self::Private => "That place belongs to the editor's own state.",
            Self::Unreadable(error) => error.message(),
        }
    }
}

/// Where a new project goes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Target {
    root: PathBuf,
    /// The name of the project file.
    manifest: String,
    /// Whether an empty folder is already there.
    existing: bool,
}

impl Target {
    pub fn manifest_path(&self) -> PathBuf {
        self.root.join(&self.manifest)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn manifest_name(&self) -> &str {
        &self.manifest
    }
}

fn unreadable(error: &std::io::Error) -> Problem {
    Problem::Unreadable(classify(error))
}

fn within(path: &Path, folder: &Path) -> bool {
    path.ancestors().any(|held| same_file(held, folder))
}

/// The one rule of a new project's place, asked by the form and again by the
/// worker: a valid name, a real parent, and a root that is absent or a real
/// folder with nothing in it, outside the folders in `private`.
pub(in crate::studio) fn target(
    name: &str,
    parent: Option<&Path>,
    private: &[PathBuf],
) -> Result<Target, Problem> {
    if name.is_empty() {
        return Err(Problem::NoName);
    }
    let manifest = manifest::new_name(name).map_err(|_| Problem::Name)?;
    let parent = parent.ok_or(Problem::NoParent)?;
    let parent = fs::canonicalize(parent).map_err(|_| Problem::Parent)?;
    if !parent.is_dir() {
        return Err(Problem::Parent);
    }
    let mut root = parent.join(name);
    let existing = match fs::symlink_metadata(&root) {
        // A link says it is no folder of its own.
        Ok(found) if !found.is_dir() => return Err(Problem::NotFolder),
        Ok(_) => {
            root = fs::canonicalize(&root).map_err(|error| unreadable(&error))?;
            let mut held = fs::read_dir(&root).map_err(|error| unreadable(&error))?;
            if held.next().is_some() {
                return Err(Problem::Occupied);
            }
            true
        }
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(error) => return Err(unreadable(&error)),
    };
    let mut private = private
        .iter()
        .filter_map(|held| fs::canonicalize(held).ok());
    if private.any(|held| within(&root, &held)) {
        return Err(Problem::Private);
    }
    Ok(Target {
        root,
        manifest,
        existing,
    })
}

/// The five files of a new project at `target`, whose startup document is
/// `document`.
pub(in crate::studio) fn plan(
    target: Target,
    template: ProjectTemplate,
    name: &str,
    document: Vec<u8>,
) -> Result<Plan, &'static str> {
    let entry = manifest::encode(Some(Path::new(DOCUMENT))).map_err(manifest::Problem::message)?;
    let contents = [
        document,
        template.scene().as_bytes().to_vec(),
        EXPORT.as_bytes().to_vec(),
        settings(name).into_bytes(),
    ];
    let outputs = OUTPUTS.into_iter().zip(contents);
    Ok(Plan {
        root: target.root,
        expected: if target.existing {
            Expected::Empty
        } else {
            Expected::Absent
        },
        folders: ["graphs", "scenes"]
            .into_iter()
            .chain(ASSETS)
            .map(String::from)
            .collect(),
        outputs: outputs
            .map(|(path, bytes)| Output::new(path, bytes))
            .collect(),
        manifest: Output::new(&target.manifest, entry),
    })
}

#[cfg(test)]
mod tests;
