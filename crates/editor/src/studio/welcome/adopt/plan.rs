//! What adopting a project would do, worked out from one reading of it. The same
//! reading always gives the same plan, so a confirmation can be compared with
//! what was shown. Nothing is written.

use crate::storage::manifest;
use crate::studio::welcome::document::{self, Class};
use builder::{AdoptionReport, DeclaredVersion, IGNORED, Problem, ScriptLink, ScriptUse};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use visual::catalog::{Catalog, Offer};

mod classes;

pub(super) use classes::{Made, group};

/// Where the first document of an adopted project goes.
pub(super) const FOLDER: &str = "graphs";
pub(super) const DOCUMENT: &str = "graphs/adopted.fwdoc";
pub(super) const REPORT: &str = "FRAMEWORKS_MIGRATION.md";
/// Classes one document is given at most. The codec takes more declarations
/// (`visual::semantic::MAX_SYMBOLS`), but making them costs far more than
/// linearly and the review would not come back.
const MOST_CLASSES: usize = 512;

const TOO_MANY: &str = "More than 512 classes would be made, which one document does not take";
const BINARY: &str = "Manual migration — binary, so it is not looked into";

/// What the user decided about the plan.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Options {
    /// A first document, against registering the project without one.
    pub workspace: bool,
    pub skeletons: bool,
    pub report: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Mark {
    /// Nothing to do about it.
    Kept,
    /// It gets or shares a class skeleton, when those are generated.
    Class(String),
    Manual(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub section: &'static str,
    pub title: String,
    pub detail: String,
    pub mark: Mark,
}

impl Row {
    fn new(section: &'static str, title: String, detail: String, mark: Mark) -> Self {
        Self {
            section,
            title,
            detail,
            mark,
        }
    }

    /// What becomes of it with `options`.
    pub fn status(&self, options: Options) -> Option<&str> {
        match &self.mark {
            Mark::Kept => None,
            Mark::Class(_) if !options.workspace => {
                Some("Manual migration — no visual workspace is created")
            }
            Mark::Class(_) if !options.skeletons => {
                Some("Manual migration — class skeletons are not generated")
            }
            Mark::Class(label) | Mark::Manual(label) => Some(label),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Plan {
    root: PathBuf,
    read: AdoptionReport,
    manifest: String,
    classes: Vec<Made>,
    /// What the catalog offers for the bases of the classes.
    offers: Vec<Offer>,
    catalog: bool,
    refused: Option<&'static str>,
    graphs: Option<&'static str>,
    report_present: bool,
    header: Vec<String>,
    warnings: Vec<String>,
    rows: Vec<Row>,
}

/// Why `graphs` cannot take the document, when it cannot.
fn graphs_problem(root: &Path) -> Option<&'static str> {
    let folder = root.join(FOLDER);
    match std::fs::symlink_metadata(&folder) {
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(_) => Some("The graphs folder cannot be looked at"),
        Ok(found) if !found.is_dir() => Some("graphs is not an ordinary folder"),
        Ok(_) if folder.join(IGNORED).exists() => {
            Some("The graphs folder is left out of the project by its .gdignore")
        }
        Ok(_) => None,
    }
}

impl Plan {
    /// Read the project in `root` and plan its adoption with `catalog`, when one
    /// serves. It takes a while, so it is not for the thread of the window.
    pub fn inspect(
        root: &Path,
        catalog: Option<&Catalog>,
        cancel: &AtomicBool,
    ) -> Result<Self, String> {
        let read = AdoptionReport::inspect(root, cancel).map_err(|error| error.to_string())?;
        let report_present = match std::fs::symlink_metadata(root.join(REPORT)) {
            Ok(_) => true,
            Err(error) if error.kind() == ErrorKind::NotFound => false,
            Err(error) => {
                return Err([REPORT, " cannot be looked at: ", &error.to_string()].concat());
            }
        };
        let (classes, verdicts) = group(read.scripts(), catalog);
        let offers = catalog.map_or_else(Vec::new, |catalog| {
            let offered = classes.iter().map(|made| catalog.offer_class(&made.base));
            offered.flatten().collect()
        });
        let refused = match catalog {
            _ if classes.len() > MOST_CLASSES => Some(TOO_MANY),
            Some(catalog) if !classes.is_empty() => {
                let wanted: Vec<Class<'_>> = classes.iter().map(Made::class).collect();
                document::build(catalog, &wanted).err()
            }
            _ => None,
        };
        let mut rows = inventory(&read);
        for held in read.autoloads() {
            let singleton = if held.singleton { " (singleton)" } else { "" };
            rows.push(Row::new(
                "Autoloads",
                held.name.clone(),
                [&held.path, singleton].concat(),
                classes::autoload(held, &classes, &verdicts),
            ));
        }
        rows.extend(classes::uses(&classes, &verdicts));
        rows.extend(findings(&read));
        Ok(Self {
            root: root.to_path_buf(),
            manifest: manifest::folder_name(root),
            header: header(&read),
            warnings: warnings(&read, catalog.is_some()),
            catalog: catalog.is_some(),
            graphs: graphs_problem(root),
            read,
            classes,
            offers,
            refused,
            report_present,
            rows,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn name(&self) -> &str {
        self.read.name()
    }

    /// The name of the project file.
    pub fn manifest(&self) -> &str {
        &self.manifest
    }

    pub fn classes(&self) -> &[Made] {
        &self.classes
    }

    pub fn header(&self) -> &[String] {
        &self.header
    }

    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub const fn catalog(&self) -> bool {
        self.catalog
    }

    /// Why class skeletons cannot be generated although there are candidates.
    pub const fn refused(&self) -> Option<&'static str> {
        self.refused
    }

    /// Why there can be no visual workspace.
    pub const fn graphs(&self) -> Option<&'static str> {
        self.graphs
    }

    /// A migration report is there already and is never touched.
    pub const fn report_present(&self) -> bool {
        self.report_present
    }

    /// Whether something keeps the project from running native code.
    pub fn blocked(&self) -> bool {
        !self.read.leftovers().is_empty()
    }

    /// Everything applicable is on at first.
    pub fn initial(&self) -> Options {
        Options {
            workspace: true,
            skeletons: !self.classes.is_empty(),
            report: !self.report_present,
        }
    }

    /// `options` as this plan can honour them.
    pub fn fitted(&self, options: Options) -> Options {
        Options {
            workspace: options.workspace,
            skeletons: options.skeletons && !self.classes.is_empty(),
            report: options.report && !self.report_present,
        }
    }

    /// Why `options` cannot be confirmed.
    pub fn unfit(&self, options: Options) -> Option<&'static str> {
        if !options.workspace {
            return None;
        }
        self.graphs.or(self.refused.filter(|_| options.skeletons))
    }

    /// Every file that is created, in the order of publication.
    pub fn outputs(&self, options: Options) -> impl Iterator<Item = &str> {
        let document = options.workspace.then_some(DOCUMENT);
        let report = options.report.then_some(REPORT);
        let named = [document, Some(self.manifest.as_str()), report];
        named.into_iter().flatten()
    }

    /// What is not as `seen` had it, of what `options` depends on.
    pub fn differences(&self, seen: &Self, options: Options) -> Vec<&'static str> {
        let (now, then) = (&self.read, &seen.read);
        let skeletons = options.workspace && options.skeletons;
        let settings = now.name() != then.name()
            || now.features() != then.features()
            || now.main_scene() != then.main_scene()
            || now.actions() != then.actions()
            || now.autoloads() != then.autoloads()
            || now.layers_2d() != then.layers_2d()
            || now.layers_3d() != then.layers_3d();
        let files = now.scenes() != then.scenes()
            || now.binary_scenes() != then.binary_scenes()
            || now.resources() != then.resources()
            || now.extensions() != then.extensions();
        let classes = skeletons
            && (self.classes != seen.classes
                || self.offers != seen.offers
                || self.refused != seen.refused);
        let changed = [
            (settings, "Project settings"),
            (files, "Scenes, resources and extensions"),
            (now.scripts() != then.scripts(), "Scripts of scene nodes"),
            (now.leftovers() != then.leftovers(), "Migration findings"),
            (now.problems() != then.problems(), "What could be read"),
            (classes, "Planned classes and catalog offers"),
            (
                options.workspace && self.graphs != seen.graphs,
                "The graphs folder",
            ),
            (
                options.report && self.report_present != seen.report_present,
                REPORT,
            ),
            (self.manifest != seen.manifest, "The project file name"),
        ];
        let differing = changed.into_iter().filter(|(differs, _)| *differs);
        differing.map(|(_, what)| what).collect()
    }
}

fn header(read: &AdoptionReport) -> Vec<String> {
    let version = match read.version() {
        DeclaredVersion::Supported => String::from("4.8"),
        DeclaredVersion::Other(held) => [held, " (not 4.8; it is not rewritten)"].concat(),
        DeclaredVersion::Unknown => String::from("unknown (it is not rewritten)"),
    };
    let counted = |held: usize, what: &str| [&held.to_string(), " ", what].concat();
    let layers = read.layers_2d().len() + read.layers_3d().len();
    let files = [
        counted(read.scenes().len(), "scenes"),
        counted(read.binary_scenes().len(), "binary scenes"),
        counted(read.resources().len(), "resources"),
        counted(read.extensions().len(), "extensions"),
    ]
    .join(" · ");
    let settings = [
        counted(read.actions().len(), "input actions"),
        counted(layers, "physics layers"),
        counted(read.autoloads().len(), "autoloads"),
        counted(read.scripts().len(), "script uses"),
        counted(read.leftovers().len(), "findings"),
    ]
    .join(" · ");
    Vec::from([
        ["Project: ", read.name()].concat(),
        ["Declared Godot version: ", &version].concat(),
        [
            "Main scene: ",
            read.main_scene().map_or("none", |held| held),
        ]
        .concat(),
        files,
        settings,
    ])
}

fn warnings(read: &AdoptionReport, catalog: bool) -> Vec<String> {
    let mut warnings = Vec::new();
    if read.partial() {
        warnings.push(String::from(
            "Coverage is partial: some scenes or resources could not be looked into. Nothing is inferred from them.",
        ));
    }
    if !read.leftovers().is_empty() {
        warnings.push(String::from(
            "There are migration blockers. Registering the project does not make it runnable.",
        ));
    }
    if !catalog {
        warnings.push(String::from(
            "No compatible Godot 4.8 catalog is stored, so no class skeletons are offered. Adopt without them, or go Back, prepare the catalog from New Project and import again.",
        ));
    }
    warnings.push(String::from(
        "Not every script is referenced by a scene, and extensions are not checked.",
    ));
    warnings
}

/// What the project holds, apart from its scripts and findings.
fn inventory(read: &AdoptionReport) -> Vec<Row> {
    let mut rows = Vec::new();
    let kept = |section, title: &str, detail: &str| {
        Row::new(section, title.to_owned(), detail.to_owned(), Mark::Kept)
    };
    let unseen = |section, title: &str, detail: &str| {
        let mark = Mark::Manual(String::from(BINARY));
        Row::new(section, title.to_owned(), detail.to_owned(), mark)
    };
    for action in read.actions() {
        rows.push(kept("Input actions", action, "Input action"));
    }
    let layers = [("2D", read.layers_2d()), ("3D", read.layers_3d())];
    for (dimension, held) in layers {
        for layer in held {
            let number = layer.number.to_string();
            let detail = [dimension, " physics layer ", &number].concat();
            rows.push(kept("Physics layers", &layer.name, &detail));
        }
    }
    for scene in read.scenes() {
        rows.push(kept("Scenes", scene, "Scene"));
    }
    for scene in read.binary_scenes() {
        rows.push(unseen("Scenes", scene, "Binary scene"));
    }
    for resource in read.resources() {
        let binary = Path::new(resource)
            .extension()
            .is_some_and(|held| held.eq_ignore_ascii_case("res"));
        if binary {
            rows.push(unseen("Resources", resource, "Binary resource"));
        } else {
            rows.push(kept("Resources", resource, "Resource"));
        }
    }
    for extension in read.extensions() {
        let detail = "GDExtension descriptor; its library is not opened";
        rows.push(kept("Extensions", extension, detail));
    }
    rows
}

/// What blocks native code, the same kinds together, and what was not read.
fn findings(read: &AdoptionReport) -> Vec<Row> {
    let manual = |why: &str| Mark::Manual(["Manual migration — ", why].concat());
    let mut leftovers: Vec<_> = read.leftovers().iter().collect();
    leftovers.sort_by(|first, second| {
        (first.why, &first.path, first.line).cmp(&(second.why, &second.path, second.line))
    });
    let mut rows = Vec::new();
    for held in leftovers {
        let mut title = held.path.clone();
        if held.line > 0 {
            title.push(':');
            title.push_str(&held.line.to_string());
        }
        let names = held.names.clone();
        rows.push(Row::new("Findings", title, names, manual(held.why)));
    }
    for problem in read.problems() {
        let (title, detail) = match problem {
            Problem::Unread { path, why } => (path.clone(), why.clone()),
            Problem::Setting { key, line } => (
                ["project.godot:", &line.to_string()].concat(),
                [key, " is not in the form Godot writes it"].concat(),
            ),
        };
        rows.push(Row::new("Not read", title, detail, manual("not read")));
    }
    rows
}

/// What a script use leads to, as it is named on screen.
fn linked(found: &ScriptUse) -> &str {
    match &found.link {
        ScriptLink::File { path, .. } => path,
        ScriptLink::Opaque(value) => value,
    }
}

#[cfg(test)]
mod tests;
