//! What the engine in use offers: kept in memory once, searched as the author
//! types, and asked of the engine again only when the author says so.

mod drift;
mod fetch;
pub(crate) mod offers;
mod pick;
mod scripts;

#[cfg(test)]
pub(super) mod tests;

pub(super) use fetch::offered;
pub(crate) use fetch::sync_catalog;
pub(super) use pick::{Deed, Pick, Seen, picks};
pub(super) use scripts::Reading;

use super::{Message, RightTab, Studio, keys};
use crate::storage::preferences::Favorite;
use iced::{Task, widget::operation};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use visual::authoring::{Refactor, Use};
use visual::catalog::{Catalog, Index};
use visual::graph::{Position, SymbolId};

/// A catalog with its index.
pub struct Held {
    pub(super) catalog: Catalog,
    pub(super) index: Index,
    /// Whether it is of the engine in use, and not of one used before.
    current: bool,
    /// What is known of the project besides.
    pub(super) reading: Reading,
    /// The input actions of the project, as they were then.
    pub(super) actions: Vec<String>,
}

#[derive(Clone)]
pub struct Shared(Arc<Held>);

impl std::fmt::Debug for Shared {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0.catalog.engine())
    }
}

impl Shared {
    pub(super) fn new(catalog: Catalog, current: bool, reading: Reading) -> Self {
        let index = Index::of(&catalog);
        Self(Arc::new(Held {
            catalog,
            index,
            current,
            reading,
            actions: Vec::new(),
        }))
    }

    /// The same with the input actions of the project in `folder`. One that
    /// cannot be read offers none, and building says why.
    fn within(self, folder: Option<&super::build::project::Folder>) -> Self {
        let known = folder.and_then(|folder| builder::actions(folder.path()).ok());
        match (Arc::try_unwrap(self.0), known) {
            (Ok(held), Some(actions)) => Self(Arc::new(Held { actions, ..held })),
            (Ok(held), None) => Self(Arc::new(held)),
            (Err(shared), _) => Self(shared),
        }
    }

    pub(super) fn catalog(&self) -> &Catalog {
        &self.0.catalog
    }

    /// The same, when it is of the engine in use.
    pub(super) fn exact(&self) -> Option<&Catalog> {
        self.0.current.then_some(&self.0.catalog)
    }

    /// Whether it holds the classes the project's extensions had when they were
    /// last read.
    pub(super) fn holds_classes(&self) -> bool {
        self.0.reading.holds_classes()
    }
}

#[derive(Clone, Debug)]
pub enum Msg {
    /// Ask the engine to describe itself and what the project adds to it.
    Sync,
    /// Ask the engine to describe itself alone, which runs nothing of a project.
    Prepare,
    /// Take the members the document in front uses as the engine states them
    /// now.
    Update,
    Cancel,
    Taken(u64, Result<Option<Shared>, String>),
    /// Keep this entry of the palette at hand, or stop doing so.
    Favorite(Favorite),
    /// Use what the palette shows at this place.
    Pick(usize),
    /// Show the palette with this typed in it.
    Find(String),
    /// Type into the search of the choices of a wire.
    Seek(String),
    /// Leave those choices.
    Leave,
}

#[derive(Default)]
pub(super) struct State {
    held: Option<Shared>,
    token: u64,
    cancel: Option<Arc<AtomicBool>>,
    /// Whether the engine itself is being asked, and not what was kept of it.
    asking: bool,
    /// What the palette found for what is typed.
    pub picks: Vec<Pick>,
    /// Why the engine did not answer the last time.
    pub failed: Option<String>,
    /// The project what is held was read for.
    project: Option<PathBuf>,
    /// Whether what was kept has been read for that project.
    loaded: bool,
}

impl State {
    #[cfg(test)]
    pub fn know(&mut self, held: Shared) {
        self.held = Some(held);
    }

    /// Whether what was kept of the engine was read for the project in use.
    #[cfg(test)]
    pub const fn read_kept(&self) -> bool {
        self.loaded
    }

    pub fn held(&self) -> Option<&Held> {
        self.held.as_ref().map(|held| &*held.0)
    }

    /// The catalog, for work away from the interface.
    pub fn shared(&self) -> Option<Shared> {
        self.held.clone()
    }

    pub const fn busy(&self) -> bool {
        self.cancel.is_some() && self.asking
    }

    fn begin(&mut self) -> (u64, Arc<AtomicBool>) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.token = self.token.wrapping_add(1);
        if let Some(before) = self.cancel.replace(Arc::clone(&cancel)) {
            before.store(true, Ordering::Release);
        }
        (self.token, cancel)
    }

    /// Drop what is on its way: it was asked of another engine or project,
    /// and what is kept is read again.
    pub(super) fn discard(&mut self) {
        self.token = self.token.wrapping_add(1);
        if let Some(flag) = self.cancel.take() {
            flag.store(true, Ordering::Release);
        }
        self.asking = false;
        self.loaded = false;
    }

    /// What the palette says about where its entries come from.
    pub fn told(&self) -> &'static str {
        match self.held() {
            _ if self.busy() => "Asking the engine what it offers…",
            None => "Engine members: Tools · Sync Project Catalog",
            Some(held) if held.current => held.reading.told(),
            Some(_) => "Engine members as last read · sync to update",
        }
    }
}

impl Studio {
    pub(super) fn reference(&mut self, message: Msg) -> Task<Message> {
        match message {
            Msg::Sync => return self.sync_reference(),
            Msg::Update => return self.update_members(),
            Msg::Cancel => {
                if let Some(cancel) = &self.reference.cancel {
                    cancel.store(true, Ordering::Release);
                }
            }
            Msg::Taken(token, answer) if token == self.reference.token => {
                let asked = std::mem::take(&mut self.reference.asking);
                let cancel = self.reference.cancel.take();
                let canceled = cancel.is_some_and(|flag| flag.load(Ordering::Acquire));
                match answer {
                    Ok(Some(held)) => {
                        self.reference.held = Some(held);
                        if asked {
                            self.status = "The catalog of the engine is up to date";
                        }
                        self.seek_palette();
                        self.seek_offer(None);
                    }
                    Ok(None) if asked => self.status = "The catalog of the engine was prepared",
                    Ok(None) => {}
                    // What the author stopped is no failure of the engine.
                    Err(_) if canceled => self.status = "The catalog sync was canceled",
                    Err(error) => {
                        self.status = "The engine could not describe itself";
                        self.reference.failed = Some(error);
                    }
                }
                if asked {
                    return self.catalog_prepared();
                }
            }
            Msg::Prepare => return self.prepare_reference(),
            Msg::Taken(..) => {}
            Msg::Pick(at) => {
                let position = self.add_position.take();
                if at < self.reference.picks.len() {
                    let pick = self.reference.picks.swap_remove(at);
                    self.take_pick(pick, position, None);
                }
                self.seek_palette();
            }
            Msg::Find(text) => {
                let focus = self.update(Message::FocusPalette);
                self.search = text;
                self.seek_palette();
                return focus;
            }
            Msg::Favorite(entry) => {
                self.prefs.favor(entry);
                self.store_preferences();
                self.seek_palette();
            }
            Msg::Seek(text) => self.seek_offer(Some(text)),
            Msg::Leave => self.offer = None,
        }
        Task::none()
    }

    /// The class the graph in front runs as an instance of.
    pub(super) fn writing(&self) -> Option<SymbolId> {
        let document = self.workspace.document()?;
        let symbols = document.authoring().symbols();
        let home = symbols.home(self.workspace.active.graph());
        symbols.function_of(home)?.owner
    }

    /// What the answers of the palette depend on, besides what is typed.
    pub(super) fn palette_about(&self) -> (Option<SymbolId>, Option<SymbolId>) {
        (self.writing(), self.declarations.selected())
    }

    /// Open the palette to add a node, searching from nothing. What is picked
    /// goes to `at`, or where the canvas looks when there is none.
    pub(super) fn open_palette(&mut self, at: Option<Position>) -> Task<Message> {
        self.inspector = true;
        self.right = RightTab::Palette;
        self.add_position = at;
        if !self.search.is_empty() {
            self.search.clear();
            self.seek_palette();
        }
        operation::focus(keys::PALETTE_ID)
    }

    /// Find again what the palette shows of the engine.
    pub(super) fn seek_palette(&mut self) {
        let found = match (self.reference.held(), self.authoring()) {
            (Some(held), Some(authoring)) => {
                let seen = Seen {
                    symbols: authoring.symbols(),
                    writing: self.writing(),
                    inspected: self.declarations.selected(),
                    wire: None,
                };
                answers_of(held, &seen, &self.search, &self.prefs.favorites)
            }
            _ => Vec::new(),
        };
        self.reference.picks = found;
    }

    /// Do what `pick` says: place a node, replace a function or take a class.
    pub(super) fn take_pick(
        &mut self,
        pick: Pick,
        position: Option<Position>,
        wire: Option<(visual::graph::Endpoint, bool)>,
    ) {
        let graph = self.workspace.active.graph();
        let refactor = match pick.deed {
            pick::Deed::Refused(reason) => {
                self.status = reason;
                return;
            }
            pick::Deed::Use(offer, usage) => {
                let position = match position {
                    Some(position) => position,
                    None => self.next_position(visual::graph::Kind::Branch),
                };
                Refactor::Use(Box::new(Use {
                    offer: *offer,
                    usage,
                    graph,
                    position,
                    wire,
                }))
            }
            pick::Deed::Refactor(refactor) => {
                if let Some(symbol) = self.refactor(&refactor, "Change applied") {
                    self.declarations.select(Some(symbol));
                }
                return;
            }
        };
        let key = self.workspace.active.document();
        let planned = self.workspace.document().map(|held| held.plan(&refactor));
        let done = match planned {
            Some(Ok(plan)) => self.workspace.commit(key, plan),
            Some(Err(error)) => Err(error),
            None => return,
        };
        match done {
            Ok(made) => {
                self.status = "Node added";
                self.refresh_selection();
                self.select(made.node);
            }
            Err(error) => self.status = error.message(),
        }
    }
}

/// What the palette shows of the engine: what answers `typed`, the favorites
/// first, and only the favorites while nothing is typed.
fn answers_of(held: &Held, seen: &Seen<'_>, typed: &str, favorites: &[Favorite]) -> Vec<Pick> {
    if typed.trim().is_empty() {
        let kept = favorites.iter().filter_map(|kept| {
            let found = picks(held, seen, &kept.label);
            found.into_iter().find(|pick| pick.favorite() == *kept)
        });
        return kept.collect();
    }
    let mut found = picks(held, seen, typed);
    found.sort_by_key(|pick| !favorites.contains(&pick.favorite()));
    found
}
