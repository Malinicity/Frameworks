//! Where what is held of the engine comes from: the stored catalog, read
//! without starting anything, and the engine itself when the author asks.

use super::{Msg, Reading, Shared, scripts};
use crate::studio::build::project::Folder;
use crate::studio::build::spawn;
use crate::studio::trust::{self, SAFE_MODE, Warrant};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use visual::catalog::Catalog;

const ASKING: &str = "Asking the engine what it offers…";

/// What is known of the engine and of the project in `folder`, for a build
/// nobody looks at.
pub(in crate::studio) fn offered(
    root: &Path,
    engine: &Path,
    folder: &Folder,
    cancel: &AtomicBool,
) -> Option<Shared> {
    let held = builder::stored(root, Some(engine), cancel)?;
    let project = Some((folder, scripts::Ours::default()));
    let at = (root, Some(engine));
    let (catalog, reading) = scripts::kept(at, project, held.catalog, cancel);
    Some(Shared::new(catalog, held.current, reading))
}

/// Ask the engine what it offers, and with a project what the project adds to
/// it: the sync of the editor.
fn synced(
    (root, engine): (&Path, Option<&Path>),
    project: Option<(Option<&Warrant>, &Folder, scripts::Ours)>,
    cancel: &AtomicBool,
) -> Result<(Catalog, Reading), String> {
    let catalog = builder::refresh(root, engine, cancel);
    let catalog = catalog.map_err(|error| error.to_string())?;
    match project {
        Some(asked) => of_project((root, engine), asked, catalog, cancel),
        None => Ok(scripts::kept((root, engine), None, catalog, cancel)),
    }
}

/// What a sync nobody looks at found.
pub(crate) struct Synced {
    pub(crate) engine: String,
    pub(crate) classes: usize,
    /// What was read of the project: `none`, `never`, `kept`, `fresh` or
    /// `failed`.
    pub(crate) project: &'static str,
    /// The scripts the engine could not load, or why the project was not read.
    pub(crate) problems: Vec<String>,
}

/// [`synced`] for the machine interface; the classes of `project` are loaded
/// only when it is given.
pub(crate) fn sync_catalog(
    (root, engine): (&Path, &Path),
    project: Option<(Option<&Warrant>, &Folder)>,
    cancel: &AtomicBool,
) -> Result<Synced, String> {
    let project = project.map(|(warrant, folder)| (warrant, folder, scripts::Ours::default()));
    let (catalog, reading) = synced((root, Some(engine)), project, cancel)?;
    let (project, problems) = match reading {
        Reading::Alone => ("none", Vec::new()),
        Reading::Never => ("never", Vec::new()),
        Reading::Kept => ("kept", Vec::new()),
        Reading::Fresh { broken } => ("fresh", broken),
        Reading::Failed { why, .. } => ("failed", Vec::from([why])),
    };
    Ok(Synced {
        engine: String::from(catalog.engine()),
        classes: catalog.owners().len(),
        project,
        problems,
    })
}

/// What a sync reads of the project once the engine described itself. That
/// loads the project's extensions, so the grant is asked again first.
pub(super) fn of_project(
    (root, engine): (&Path, Option<&Path>),
    (warrant, folder, ours): (Option<&Warrant>, &Folder, scripts::Ours),
    catalog: Catalog,
    cancel: &AtomicBool,
) -> Result<(Catalog, Reading), String> {
    trust::check(warrant)?;
    Ok(scripts::read(root, engine, (folder, ours), catalog, cancel))
}

/// The catalog kept from before, as opening and inspecting read it: no engine
/// is started, and the classes of the project wait for an explicit sync.
pub(super) fn passive(root: &Path, folder: Option<&Folder>, cancel: &AtomicBool) -> Option<Shared> {
    let held = builder::last_stored(root, cancel)?;
    let shared = Shared::new(held.catalog, held.current, Reading::Alone);
    Some(shared.within(folder))
}

impl Studio {
    /// Read the catalog kept from before. No engine is asked anything.
    pub(in crate::studio) fn load_reference(&mut self) -> Task<Message> {
        self.reference.project = self.project_path().map(Path::to_path_buf);
        self.reference.loaded = true;
        // A failure said of the project before says nothing of this one.
        self.reference.failed = None;
        let project = self.project_folder();
        self.reference.asking = false;
        self.fetch(move |root, _, cancel| Ok(passive(root, project.as_ref(), cancel)))
    }

    /// Read what was kept the first time a document is shown without it, and
    /// again when another project is chosen.
    pub(in crate::studio) fn follow_reference(&mut self) -> Task<Message> {
        if self.confined() || self.reference.busy() {
            return Task::none();
        }
        let reference = &self.reference;
        let known = reference.loaded || reference.held.is_some();
        if known && reference.project.as_deref() == self.project_path() {
            return Task::none();
        }
        self.load_reference()
    }

    /// Ask the engine what it offers and what the project adds to it, which
    /// loads the project's extensions: Safe Mode does not sync.
    pub(super) fn sync_reference(&mut self) -> Task<Message> {
        if self.reference.busy() {
            self.status = "The engine is already being asked";
            return Task::none();
        }
        if self.stranger().is_some() {
            self.status = SAFE_MODE;
            return Task::none();
        }
        self.status = ASKING;
        self.reference.failed = None;
        self.reference.asking = true;
        let project = self.project_folder();
        let warrant = self.warrant();
        let ours = self.ours();
        self.fetch(move |root, engine, cancel| {
            let asked = project
                .as_ref()
                .map(|folder| (warrant.as_ref(), folder, ours));
            let (catalog, reading) = synced((root, engine), asked, cancel)?;
            let held = Shared::new(catalog, true, reading);
            Ok(Some(held.within(project.as_ref())))
        })
    }

    /// Ask the engine to describe itself alone, for a form that needs a catalog
    /// without any project's extensions. It is only stored: what is held for
    /// the project in use stays.
    pub(super) fn prepare_reference(&mut self) -> Task<Message> {
        if self.reference.busy() {
            self.status = "The engine is already being asked";
            return Task::none();
        }
        self.status = ASKING;
        self.reference.failed = None;
        self.reference.asking = true;
        self.reference.loaded = false;
        self.fetch(|root, engine, cancel| {
            let made = builder::refresh(root, engine, cancel);
            made.map(|_| None).map_err(|error| error.to_string())
        })
    }

    fn fetch(
        &mut self,
        job: impl FnOnce(&Path, Option<&Path>, &AtomicBool) -> Result<Option<Shared>, String>
        + Send
        + 'static,
    ) -> Task<Message> {
        let Some(root) = self.build.store.clone() else {
            return Task::none();
        };
        let engine = self.prefs.engine.clone();
        let engine = engine
            .or_else(|| std::env::var_os(crate::studio::run::project::ENGINE).map(PathBuf::from));
        let (token, cancel) = self.reference.begin();
        spawn(
            move || job(&root, engine.as_deref(), &cancel),
            move |answer| {
                let answer = answer.map_err(str::to_owned).and_then(|held| held);
                Message::Reference(Msg::Taken(token, answer))
            },
        )
    }
}
