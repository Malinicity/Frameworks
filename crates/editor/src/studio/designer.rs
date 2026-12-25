//! The picture of a widget: where Godot put each control of the class that makes it and what
//! its themes make it draw, in a window of a chosen resolution stretched as the project says.
//! The engine runs unseen, off the interface thread, on a preview project made from the last
//! build and the files of the user's project the class shows, and draws the pixels of the
//! picture. Nothing here lays anything out.

use super::build::{Product, Source, spawn};
use super::trust::SAFE_MODE;
use super::{Message, Studio};
use builder::{PreviewControl, PreviewPixels, Screen, ViewSize};
use iced::Task;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use visual::graph::SymbolId;
use visual::semantic::{PartId, Widget, WidgetClass};

mod fonts;
mod job;
mod places;
#[cfg(test)]
mod tests;

pub use fonts::Typeface;
pub(in crate::studio) use places::{GRID, Places, places};

/// The window resolutions offered besides the typed one, width by height.
pub(in crate::studio) const SIZES: [(u32, u32); 6] = [
    (1920, 1080),
    (1280, 720),
    (1152, 648),
    (800, 600),
    (720, 1280),
    (390, 844),
];

/// The longest side of a window the engine is asked for.
const SIDE: u32 = 16_384;

const UNBUILT: &str = "Build the document to preview this widget";
const NOT_A_SIDE: &str = "A side of the window is a whole number from 1 to 16384";

/// A side of the typed window size.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Width,
    Height,
}

#[derive(Clone, Debug)]
pub enum Msg {
    /// Open the list of sizes, or close it.
    Sizes,
    /// Choose this window and lay the widget out in it.
    Size(ViewSize),
    Type(Side, String),
    /// Choose the typed size.
    Apply,
    Show,
    Cancel,
    /// A class of the list is held, to be dropped on the picture.
    Carry(WidgetClass),
    /// It was let go of elsewhere, or given up.
    Uncarry,
    /// What the run with this token answered.
    Laid(u64, Result<Shown, String>),
}

/// What a run that laid the widget out told.
#[derive(Clone, Debug)]
pub struct Shown {
    /// The window and the canvas the controls are in.
    pub screen: Screen,
    pub controls: Vec<PreviewControl>,
    /// The fonts the texts of the controls name by number.
    pub fonts: Vec<Typeface>,
    /// A line for each file of the project the picture goes without.
    pub withheld: Vec<String>,
    /// What Godot drew of the canvas; `None` when it drew nothing.
    pub pixels: Option<PreviewPixels>,
}

/// The widget a picture is of: the document and its declaration.
type Of = (u64, SymbolId);

/// What the last run that answered told.
pub(in crate::studio) struct Picture {
    pub of: Of,
    /// What the build it shows was made from.
    pub source: Source,
    pub laid: Result<Shown, String>,
    /// The widget as the build has it; `None` when it was never pictured while the documents
    /// were the built ones, and then where its controls are now is not known.
    pub built: Option<Widget>,
}

struct Running {
    token: u64,
    cancel: Arc<AtomicBool>,
    of: Of,
    source: Source,
    built: Option<Widget>,
}

pub struct State {
    pub(in crate::studio) view: ViewSize,
    width: Option<String>,
    height: Option<String>,
    pub(in crate::studio) sizes_open: bool,
    /// The class being dragged from the list.
    pub(in crate::studio) carried: Option<WidgetClass>,
    token: u64,
    running: Option<Running>,
    picture: Option<Picture>,
    /// Each widget as the last build it was pictured from has it.
    pictured: BTreeMap<Of, (Source, Widget)>,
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
            carried: None,
            token: 0,
            running: None,
            picture: None,
            pictured: BTreeMap::new(),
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

    /// The window the project opens by itself, as the last picture was told.
    pub(in crate::studio) fn project_window(&self) -> Option<ViewSize> {
        let shown = self.picture.as_ref()?.laid.as_ref().ok()?;
        Some(shown.screen.project_window)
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

    /// The typed size, when both sides are ones a window can have.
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

    /// Take a run of `of` in the chosen window, in place of any in progress.
    pub(in crate::studio) fn begin(&mut self, of: Of, source: Source) -> (u64, Arc<AtomicBool>) {
        self.cancel();
        self.token = self.token.wrapping_add(1);
        let cancel = Arc::new(AtomicBool::new(false));
        self.running = Some(Running {
            token: self.token,
            cancel: Arc::clone(&cancel),
            of,
            source,
            built: None,
        });
        (self.token, cancel)
    }

    /// Keep for the run in progress the widget its build has: `current` when the documents
    /// are the built ones, or else what was kept for the same build. Edited documents tell
    /// nothing of what was built.
    pub(in crate::studio) fn keep(&mut self, current: Widget, unchanged: bool) {
        let Some(running) = self.running.as_mut() else {
            return;
        };
        if unchanged {
            let held = (running.source.clone(), current);
            self.pictured.insert(running.of, held);
        }
        let held = self.pictured.get(&running.of);
        let held = held.filter(|(source, _)| *source == running.source);
        running.built = held.map(|(_, widget)| widget.clone());
    }

    fn answered(&mut self, token: u64, laid: Result<Shown, String>) -> bool {
        let Some(running) = self.running.take_if(|held| held.token == token) else {
            return false;
        };
        self.picture = Some(Picture {
            of: running.of,
            source: running.source,
            laid,
            built: running.built,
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

impl Studio {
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
            Msg::Carry(class) => self.designer.carried = Some(class),
            Msg::Uncarry => self.designer.carried = None,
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
