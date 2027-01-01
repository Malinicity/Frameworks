//! The scenes and resources of the engine project, for an author who chooses
//! one: what it holds, what uses a class, and what a graph takes of it. They
//! are read as data, and changed only in Godot.

mod dropped;
pub(super) use dropped::resource_path;
pub(super) mod intake;
pub(super) mod removing;
pub(crate) use removing::delete_assets;
#[cfg(test)]
mod tests;

use super::build::project::class_name;
use super::build::spawn;
use super::files::Dialog;
use super::{Message, RightTab, Studio};
use builder::{Asset, Held, Scenes};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Asset as Taken, Placing, Refactor, Whose};
use visual::graph::Kind;

/// Most rows shown for one search.
const MOST: usize = 200;

pub(super) const NO_PROJECT: &str = "Choose the folder of your project in File > Preferences first";
const UNKNOWN: &str = "Nothing known here is of that class · open the document that declares it, or sync the project catalog";
const HELD: &str = "The build is being activated · try again in a moment";
const UNREAD: &str = "What this node is could not be read";
pub const OUTSIDE: &str = "Only a file of the project can be referred to";
const NOT_OF_GRAPHS: &str = "The project holds nothing a graph can refer to under that name";

/// What is being chosen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sort {
    Scenes,
    Resources,
}

/// What the project has, as it was when it was read.
#[derive(Debug, Default)]
pub struct Found {
    pub assets: Vec<Asset>,
    /// Files that have an instance of the class asked about, with how many.
    pub using: Vec<(String, usize)>,
    /// Files that could not be read, with the reason.
    pub broken: Vec<(String, String)>,
}

/// What is asked and what was found.
#[derive(Clone, Debug)]
pub struct Form {
    pub sort: Sort,
    /// The class whose scenes are asked for.
    pub class: Option<String>,
    pub filter: String,
    pub found: Option<Result<Arc<Found>, String>>,
    /// The scene whose nodes are shown.
    pub chosen: Option<usize>,
    pub error: Option<&'static str>,
    /// Set while files are being chosen to be deleted.
    pub removing: Option<removing::Removing>,
    token: u64,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Pick(Sort),
    /// The scenes that have an instance of this class.
    Using(String),
    Read(u64, Result<Arc<Found>, String>),
    Filter(String),
    /// Show the nodes of a scene.
    Show(usize),
    /// Refer to a scene or a resource from the graph in front.
    Take(usize),
    /// Reach a node of the scene from the graph in front.
    Node(usize, usize),
    /// A class for what the root of the scene is.
    Derive(usize),
    /// A file was dropped on the window.
    Dropped(PathBuf),
    /// The file at this resource path, among what the project holds.
    Located(String, Result<Arc<Found>, String>),
    /// What a look for new files of the project at this folder ended with.
    Arrived(PathBuf, intake::Answer),
    /// Deleting asset files.
    Removing(removing::Step),
}

impl Form {
    /// The files to show, by their place in what was found.
    pub fn rows(&self) -> Vec<(usize, &Asset)> {
        let Some(Ok(found)) = &self.found else {
            return Vec::new();
        };
        let wanted = self.filter.trim().to_lowercase();
        let rows = found.assets.iter().enumerate().filter(|(_, held)| {
            let is_scene = !held.nodes.is_empty();
            let of_sort = is_scene == (self.sort == Sort::Scenes);
            let uses = |(path, _): &(String, usize)| *path == held.path;
            let asked = self.class.is_none() || found.using.iter().any(uses);
            let said = |text: &str| text.to_lowercase().contains(&wanted);
            let of = held.nodes.first().and_then(|root| root.held.as_ref());
            let class = of.map_or(held.class.as_str(), |of| of.class.as_str());
            (of_sort || self.class.is_some()) && asked && (said(&held.path) || said(class))
        });
        rows.take(MOST).collect()
    }

    /// How many instances of the class asked about `path` has.
    pub fn count(&self, path: &str) -> Option<usize> {
        let found = self.found.as_ref()?.as_ref().ok()?;
        let held = found.using.iter().find(|(place, _)| place == path);
        held.map(|(_, count)| *count)
    }

    fn asset(&self, at: usize) -> Option<&Asset> {
        self.found.as_ref()?.as_ref().ok()?.assets.get(at)
    }
}

pub(super) fn read(root: &Path, class: Option<&str>) -> Result<Arc<Found>, String> {
    let cancel = AtomicBool::new(false);
    let said = |error: std::io::Error| error.to_string();
    let scenes = Scenes::read(root, &cancel).map_err(said)?;
    let mut assets = scenes.assets();
    assets.extend(builder::imported(root, &cancel).map_err(said)?);
    assets.extend(builder::videos(root, &cancel).map_err(said)?);
    assets.sort_by(|first, second| first.path.cmp(&second.path));
    Ok(Arc::new(Found {
        assets,
        using: class.map_or_else(Vec::new, |class| scenes.using(class)),
        broken: scenes.broken().to_vec(),
    }))
}

/// The assets of a project, and each file that could not be read with why.
type Listed = (Vec<Asset>, Vec<(String, String)>);

pub(crate) fn listed_assets(root: &Path) -> Result<Listed, String> {
    let found = read(root, None)?;
    Ok((found.assets.clone(), found.broken.clone()))
}

impl Studio {
    fn asset_form(&mut self) -> Option<&mut Form> {
        match &mut self.files.dialog {
            Some(Dialog::Assets(form)) => Some(form),
            _ => None,
        }
    }

    pub(super) fn assets_message(&mut self, msg: Msg) -> Task<Message> {
        // What a worker answers closes no menu.
        let msg = match msg {
            Msg::Arrived(project, answer) => return self.arrived(&project, answer),
            msg => msg,
        };
        self.menu = None;
        self.submenu = None;
        match msg {
            Msg::Arrived(..) => {}
            Msg::Removing(step) => return self.removing_message(step),
            Msg::Pick(sort) => return self.ask_assets(sort, None),
            Msg::Using(class) => return self.ask_assets(Sort::Scenes, Some(class)),
            Msg::Read(token, found) => {
                if let Some(form) = self.asset_form()
                    && form.token == token
                {
                    form.found = Some(found);
                }
            }
            Msg::Filter(text) => {
                if let Some(form) = self.asset_form() {
                    (form.filter, form.error) = (text, None);
                }
            }
            Msg::Show(at) => {
                if let Some(form) = self.asset_form() {
                    form.chosen = (form.chosen != Some(at)).then_some(at);
                    form.error = None;
                }
            }
            Msg::Dropped(path) => return self.locate(&path),
            Msg::Located(path, found) => self.refer_to(&path, found),
            Msg::Take(at) => self.use_asset(at, None),
            Msg::Node(at, node) => self.use_asset(at, Some(node)),
            Msg::Derive(at) => self.derive_class(at),
        }
        Task::none()
    }

    fn ask_assets(&mut self, sort: Sort, class: Option<String>) -> Task<Message> {
        if self.files.dialog.is_some() {
            return Task::none();
        }
        if self.project_folder().is_none() {
            self.status = NO_PROJECT;
            return Task::none();
        }
        self.checks = self.checks.wrapping_add(1);
        let token = self.checks;
        self.files.ask(Dialog::Assets(Box::new(Form {
            sort,
            class: class.clone(),
            filter: String::new(),
            found: None,
            chosen: None,
            error: None,
            removing: None,
            token,
        })));
        self.reread_assets()
    }

    /// Read the project again for the dialog that is open.
    fn reread_assets(&mut self) -> Task<Message> {
        let root = self.project_folder().map(|held| held.path().to_path_buf());
        let form = self
            .asset_form()
            .map(|form| (form.class.clone(), form.token));
        let (Some(root), Some((class, token))) = (root, form) else {
            return Task::none();
        };
        spawn(
            move || read(&root, class.as_deref()),
            move |answer| {
                let found = answer.map_err(str::to_owned).and_then(|found| found);
                Message::Assets(Msg::Read(token, found))
            },
        )
    }

    /// Where the class `held` of something in a scene is declared.
    fn whose(&self, held: &Held) -> Option<Whose> {
        let document = self.workspace.document()?;
        let symbols = document.authoring().symbols();
        let own = symbols.classes.iter().map(|class| (class.id, &class.name));
        let imports = symbols.imports.iter();
        let imports = imports.filter(|import| import.symbol.is_some());
        let imports = imports.map(|import| (import.id, &import.name));
        let natives = symbols.natives.iter();
        let natives = natives.map(|native| (native.id, &native.name));
        let mut known = own.chain(imports).chain(natives);
        if let Some((id, _)) = known.find(|(_, name)| ***name == *held.class) {
            return Some(Whose::Known(id));
        }
        for other in self.workspace.documents() {
            let mut classes = other.authoring().symbols().classes.iter();
            if let Some(class) = classes.find(|class| *class.name == *held.class) {
                return Some(Whose::Elsewhere {
                    document: other.id(),
                    symbol: class.id,
                    name: class.name.clone(),
                });
            }
        }
        let offer = self.reference.held()?.catalog.offer_class(&held.class)?;
        Some(Whose::Engine(Box::new(offer)))
    }

    fn refuse_asset(&mut self, why: &'static str) {
        self.status = why;
        if let Some(form) = self.asset_form() {
            form.error = Some(why);
        }
    }

    fn use_asset(&mut self, at: usize, node: Option<usize>) {
        if let Some(asset) = self.asset_form().and_then(|form| form.asset(at).cloned()) {
            self.place_asset(&asset, node);
        }
    }

    /// Place what refers to a file, or to a node of it.
    fn place_asset(&mut self, asset: &Asset, node: Option<usize>) {
        if self.build.holding() {
            return self.refuse_asset(HELD);
        }
        let (taken, held) = match node {
            Some(node) => {
                let Some(node) = asset.nodes.get(node) else {
                    return;
                };
                (Taken::Node(node.path.as_str().into()), node.held.clone())
            }
            None => {
                let root = asset.nodes.first();
                let of = Held {
                    class: asset.class.clone(),
                    script: None,
                };
                let stored = Taken::Stored {
                    uid: asset.uid.as_str().into(),
                    path: asset.path.as_str().into(),
                };
                (stored, root.map_or(Some(of), |root| root.held.clone()))
            }
        };
        let Some(held) = held else {
            return self.refuse_asset(UNREAD);
        };
        let Some(class) = self.whose(&held) else {
            return self.refuse_asset(UNKNOWN);
        };
        let refactor = Refactor::Place(Box::new(Placing {
            asset: taken,
            class,
            graph: self.workspace.active.graph(),
            position: self.next_position(Kind::Branch),
        }));
        let key = self.workspace.active.document();
        let planned = self.workspace.document().map(|held| held.plan(&refactor));
        let done = match planned {
            Some(Ok(plan)) => self.workspace.commit(key, plan),
            Some(Err(error)) => Err(error),
            None => return,
        };
        match done {
            Ok(made) => {
                self.files.dialog = None;
                self.refresh_selection();
                self.select(made.node);
                self.status = "Placed in the graph";
            }
            Err(error) => self.refuse_asset(error.message()),
        }
    }

    fn derive_class(&mut self, at: usize) {
        if self.build.holding() {
            return self.refuse_asset(HELD);
        }
        let Some(asset) = self.asset_form().and_then(|form| form.asset(at).cloned()) else {
            return;
        };
        let Some(held) = asset.nodes.first().and_then(|root| root.held.clone()) else {
            return self.refuse_asset(UNREAD);
        };
        let file = asset.path.rsplit('/').next();
        let stem = file.and_then(|file| file.split('.').next());
        let name = stem.map_or_else(String::new, class_name);
        let Some(base) = self.whose(&held) else {
            return self.refuse_asset(UNKNOWN);
        };
        self.files.dialog = None;
        let refactor = Refactor::Derive { name, base };
        let told = "Class added · in Godot, change the type of the root node to it";
        if let Some(id) = self.refactor(&refactor, told) {
            self.declarations.select(Some(id));
            (self.right, self.inspector) = (RightTab::Inspector, true);
        }
    }
}
