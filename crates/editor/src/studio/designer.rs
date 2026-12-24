//! The picture of a widget: where Godot put each control of the class that makes it, in a view of
//! a chosen size. The engine runs headless, off the interface thread, on a preview project made
//! from the last build and the files of the user's project the class shows. Nothing here lays
//! anything out.

use super::build::{Product, Source, spawn};
use super::run::project::{self, Game, Scratch};
use super::trust::{SAFE_MODE, Warrant};
use super::{Message, Studio};
use builder::{PreviewControl, PreviewFile, ViewSize};
use compiler::Generated;
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use visual::graph::SymbolId;
use visual::semantic::{PartId, Widget};

#[cfg(test)]
mod tests;

/// The view sizes offered besides the typed one, width by height.
pub(in crate::studio) const SIZES: [(u32, u32); 6] = [
    (1920, 1080),
    (1280, 720),
    (1152, 648),
    (800, 600),
    (720, 1280),
    (390, 844),
];

/// The longest side of a view the engine is asked for.
const SIDE: u32 = 16_384;

const UNBUILT: &str = "Build the document to preview this widget";
const NOT_A_SIDE: &str = "A side of the view is a whole number from 1 to 16384";

/// A side of the typed view size.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Width,
    Height,
}

#[derive(Clone, Debug)]
pub enum Msg {
    /// Open the list of sizes, or close it.
    Sizes,
    /// Choose this view and lay the widget out in it.
    Size(ViewSize),
    Type(Side, String),
    /// Choose the typed size.
    Apply,
    Show,
    Cancel,
    /// What the run with this token answered.
    Laid(u64, Result<Shown, String>),
}

/// What a run that laid the widget out told.
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub controls: Vec<PreviewControl>,
    /// A line for each file of the project the picture goes without.
    pub withheld: Vec<String>,
}

/// The widget a picture is of: the document and its declaration.
type Of = (u64, SymbolId);

/// What the last run that answered told.
pub(in crate::studio) struct Picture {
    pub of: Of,
    /// What the build it shows was made from.
    pub source: Source,
    pub view: ViewSize,
    pub laid: Result<Shown, String>,
}

struct Running {
    token: u64,
    cancel: Arc<AtomicBool>,
    of: Of,
    source: Source,
    view: ViewSize,
}

pub struct State {
    pub(in crate::studio) view: ViewSize,
    width: Option<String>,
    height: Option<String>,
    pub(in crate::studio) sizes_open: bool,
    token: u64,
    running: Option<Running>,
    picture: Option<Picture>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            view: ViewSize {
                width: 1280,
                height: 720,
            },
            width: None,
            height: None,
            sizes_open: false,
            token: 0,
            running: None,
            picture: None,
        }
    }
}

impl State {
    #[cfg(test)]
    const fn running(&self) -> bool {
        self.running.is_some()
    }

    /// Whether the run in progress is of the widget `of`.
    pub(in crate::studio) fn running_of(&self, of: Of) -> bool {
        self.running.as_ref().is_some_and(|held| held.of == of)
    }

    pub(in crate::studio) const fn picture(&self) -> Option<&Picture> {
        self.picture.as_ref()
    }

    /// What the field of `side` shows.
    pub(in crate::studio) fn shown(&self, side: Side) -> String {
        let (typed, held) = match side {
            Side::Width => (&self.width, self.view.width),
            Side::Height => (&self.height, self.view.height),
        };
        match typed {
            Some(typed) => typed.clone(),
            None => held.to_string(),
        }
    }

    fn choose(&mut self, view: ViewSize) {
        self.view = view;
        self.width = None;
        self.height = None;
        self.sizes_open = false;
    }

    /// The typed size, when both sides are ones a view can have.
    fn typed(&self) -> Option<ViewSize> {
        let side = |side| {
            let held = self.shown(side).trim().parse::<u32>().ok();
            held.filter(|held| (1..=SIDE).contains(held))
        };
        Some(ViewSize {
            width: side(Side::Width)?,
            height: side(Side::Height)?,
        })
    }

    fn cancel(&mut self) -> bool {
        let Some(running) = self.running.take() else {
            return false;
        };
        running.cancel.store(true, Ordering::Release);
        true
    }

    /// Take a run of `of` in the chosen view, in place of any in progress.
    fn begin(&mut self, of: Of, source: Source) -> (u64, Arc<AtomicBool>) {
        self.cancel();
        self.token = self.token.wrapping_add(1);
        let cancel = Arc::new(AtomicBool::new(false));
        self.running = Some(Running {
            token: self.token,
            cancel: Arc::clone(&cancel),
            of,
            source,
            view: self.view,
        });
        (self.token, cancel)
    }

    fn answered(&mut self, token: u64, laid: Result<Shown, String>) -> bool {
        let Some(running) = self.running.take_if(|held| held.token == token) else {
            return false;
        };
        self.picture = Some(Picture {
            of: running.of,
            source: running.source,
            view: running.view,
            laid,
        });
        true
    }
}

/// The control of `widget` the preview found at `path`, which names the controls from the root
/// down; the root is `.`.
pub(in crate::studio) fn node_at(widget: &Widget, path: &str) -> Option<PartId> {
    let root = widget.nodes.first()?.id;
    if path == "." {
        return Some(root);
    }
    path.split('/').try_fold(root, |parent, name| {
        let mut held = widget.children(parent);
        held.find(|node| &*node.name == name).map(|node| node.id)
    })
}

/// One run of the engine, with all it needs.
pub(in crate::studio) struct Job {
    token: u64,
    engine: PathBuf,
    dir: PathBuf,
    generation: builder::Generation,
    generated: Arc<Generated>,
    class: String,
    /// The user's project and the files of it the class shows.
    project: Option<PathBuf>,
    files: Vec<PreviewFile>,
    view: ViewSize,
    cancel: Arc<AtomicBool>,
    warrant: Option<Warrant>,
}

impl Job {
    #[cfg(test)]
    fn folder(&self) -> &Path {
        &self.dir
    }

    fn run(self) -> Result<Shown, String> {
        if let Some(warrant) = &self.warrant {
            warrant.check()?;
        }
        // One replaced before its thread started installs nothing.
        if self.cancel.load(Ordering::Acquire) {
            return Err(builder::LayoutError::Cancelled.to_string());
        }
        // Removed when this returns, after the library in it is let go of.
        let _scratch = Scratch::new(self.dir.clone());
        let game = Game::Preview(self.dir.clone());
        let _installed = project::prepare(&game, &self.generation, &self.generated.contract)
            .map_err(|error| error.to_string())?;
        let from = self.project.as_deref();
        let withheld = builder::preview_assets(from, &self.dir, &self.files, &self.cancel)
            .map_err(|error| error.to_string())?;
        let controls = builder::preview_layout(
            &self.engine,
            &self.dir,
            &self.class,
            self.view,
            &self.cancel,
        )
        .map_err(|error| error.to_string())?;
        Ok(Shown {
            controls,
            withheld: withheld.iter().map(ToString::to_string).collect(),
        })
    }
}

impl Studio {
    /// The files of the project the class may show: the textures of the widgets of the document,
    /// and those the build names.
    pub(in crate::studio) fn preview_files(&self, generated: &Generated) -> Vec<PreviewFile> {
        let document = self.workspace.document();
        let symbols = document.map(|held| held.authoring().symbols());
        let contents = symbols.into_iter().flat_map(|held| held.contents.iter());
        let widgets = contents.filter_map(|held| held.widget());
        let nodes = widgets.flat_map(|widget| widget.nodes.iter());
        let textures = nodes.filter_map(|node| node.texture.as_ref());
        let textures = textures.map(|held| PreviewFile {
            uid: held.uid.to_string(),
            path: held.path.to_string(),
        });
        let named = generated.loads.iter().map(|path| PreviewFile {
            uid: String::new(),
            path: path.clone(),
        });
        textures.chain(named).collect()
    }

    /// The widget the panel is about.
    pub(in crate::studio) fn widget_shown(&self) -> Option<Of> {
        let held = self.content()?;
        held.widget()?;
        Some((self.workspace.active.document(), held.id))
    }

    /// The build and the class of it that makes the widget of the panel, or why there is no
    /// picture to take. The class is found by the identity of its declaration.
    pub(in crate::studio) fn layout_ground(&self) -> Result<(&Product, &str), &'static str> {
        if self.safe_root().is_some() {
            return Err(SAFE_MODE);
        }
        let content = self.content().ok_or(UNBUILT)?;
        let widget = content.widget().ok_or(UNBUILT)?;
        let document = self.workspace.document().ok_or(UNBUILT)?;
        let product = self.build.product.as_ref().ok_or(UNBUILT)?;
        let symbols = document.authoring().symbols();
        // The class whose functions the widget calls, the most derived of them, or one that
        // inherits from it; the widget's own class when it calls none.
        let lineage = |of: SymbolId| {
            let base = move |at: &SymbolId| symbols.class(*at).and_then(|held| held.base);
            std::iter::successors(Some(of), base).take(symbols.classes.len().saturating_add(1))
        };
        let called = widget.nodes.iter().flat_map(|node| node.handlers.values());
        let owners = called.filter_map(|id| symbols.function(*id)?.runs_for());
        let most = owners.reduce(|found, owner| {
            if lineage(found).any(|held| held == owner) {
                found
            } else {
                owner
            }
        });
        let makers = match most {
            None => Vec::from([content.id]),
            Some(most) => {
                let heirs = symbols.classes.iter().map(|held| held.id);
                let heirs = heirs.filter(|held| *held != most);
                let heirs = heirs.filter(|held| lineage(*held).any(|held| held == most));
                std::iter::once(most).chain(heirs).collect()
            }
        };
        let number = document.id().number();
        let classes = &product.generated.contract.classes;
        let class = makers.into_iter().find_map(|maker| {
            let declared = (number, maker.number());
            classes.iter().find(|held| held.id == declared)
        });
        let class = class.ok_or("The last build has no class that makes this widget · build it")?;
        Ok((product, &class.name))
    }

    /// Whether the picture shows a build of an earlier document.
    pub(in crate::studio) fn picture_stale(&self) -> bool {
        let picture = self.designer.picture();
        picture.is_some_and(|held| !self.workspace.unchanged(&held.source))
    }

    /// Take a run for the widget of the panel; `None` when there is none to take.
    pub(in crate::studio) fn admit_layout(&mut self) -> Option<Job> {
        let ground = match self.stranger() {
            Some(_) => Err(SAFE_MODE),
            None => self.layout_ground(),
        };
        let held = ground.and_then(|(product, class)| {
            let store = self.build.store.as_deref();
            let state = store.and_then(Path::parent).ok_or(UNBUILT)?;
            Ok((
                state.to_path_buf(),
                product.settings.engine.clone(),
                product.generation.clone(),
                Arc::clone(&product.generated),
                String::from(class),
                product.source.clone(),
            ))
        });
        let (state, engine, generation, generated, class, source) = match held {
            Ok(held) => held,
            Err(why) => {
                self.status = why;
                return None;
            }
        };
        let of = self.widget_shown()?;
        let (token, cancel) = self.designer.begin(of, source);
        let dir = project::preview_dir(&state, token);
        let dir = dir.and_then(|dir| std::path::absolute(dir).map_err(|why| why.to_string()));
        let dir = match dir {
            Ok(dir) => dir,
            Err(why) => {
                self.designer.answered(token, Err(why));
                return None;
            }
        };
        self.status = "Laying out the widget in Godot…";
        let folder = self.project_folder();
        Some(Job {
            token,
            engine,
            dir,
            generation,
            files: self.preview_files(&generated),
            generated,
            class,
            project: folder.map(|folder| folder.path().to_path_buf()),
            view: self.designer.view,
            cancel,
            warrant: self.warrant(),
        })
    }

    fn lay_out(&mut self) -> Task<Message> {
        let Some(job) = self.admit_layout() else {
            return Task::none();
        };
        let token = job.token;
        spawn(
            move || job.run(),
            move |answer| {
                let answer = answer.map_err(String::from).and_then(|laid| laid);
                Message::Designer(Msg::Laid(token, answer))
            },
        )
    }

    pub(in crate::studio) fn designer_message(&mut self, message: Msg) -> Task<Message> {
        match message {
            Msg::Sizes => self.designer.sizes_open = !self.designer.sizes_open,
            Msg::Size(view) => {
                self.designer.choose(view);
                // A run of another size tells nothing of this one.
                self.designer.cancel();
                return self.lay_out();
            }
            Msg::Type(Side::Width, text) => self.designer.width = Some(text),
            Msg::Type(Side::Height, text) => self.designer.height = Some(text),
            Msg::Apply => match self.designer.typed() {
                Some(view) => return self.designer_message(Msg::Size(view)),
                None => self.status = NOT_A_SIDE,
            },
            Msg::Show => return self.lay_out(),
            Msg::Cancel => {
                if self.designer.cancel() {
                    self.status = "Preview canceled";
                }
            }
            Msg::Laid(token, laid) => {
                let status = match &laid {
                    Err(_) => "Godot gave no picture of the widget · see the panel",
                    Ok(shown) if !shown.withheld.is_empty() => {
                        "Godot laid out the widget without some files · see the panel"
                    }
                    Ok(_) => "Godot laid out the widget",
                };
                if self.designer.answered(token, laid) {
                    self.status = status;
                }
            }
        }
        Task::none()
    }
}
