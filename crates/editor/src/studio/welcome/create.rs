//! The form of a new project: its fields, the catalog it needs and the one
//! publication it starts, which cannot be asked twice or called back.

use super::document::{self, Class};
use super::open::{Decision, Records, resolve};
use super::publish::{self, Made, Plan, Report};
use super::templates::{self, CONTROLLER, Problem, ProjectTemplate, Target};
use super::{Hub, Msg as HubMsg, Request, Screen, Step};
use crate::storage::Disk;
use crate::studio::files::Action;
use crate::studio::trust::Consent;
use crate::studio::workspace::Document;
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::catalog::Catalog;
use visual::document::{DocumentId, GraphId};
use visual::graph::GraphError;

#[cfg(test)]
mod tests;

pub(in crate::studio) const PUBLISHING: &str = "Wait for the project to be written";
const UNREPORTED: &str = "What was written is not known · look at the folder";
const STOPPED: &str = "The new project was not completed";

#[derive(Clone, Debug)]
pub enum Msg {
    Name(String),
    Template(ProjectTemplate),
    /// The stored catalog was read; nothing when none serves.
    Catalog(Option<Arc<Catalog>>),
    Create,
    Retry,
    /// Leave an attempt that ended and go back to the fields.
    Revise,
    /// What a publication came to; nothing when its worker was lost.
    Done(u64, Option<Arc<Outcome>>),
}

/// One publication as it was confirmed. A retry runs this same plan.
#[derive(Debug)]
pub struct Job {
    plan: Plan,
    /// The graph to show once the document is open.
    body: Option<(DocumentId, GraphId)>,
}

impl Job {
    pub(super) fn root(&self) -> &Path {
        &self.plan.root
    }

    fn request(&self) -> Request {
        Request::OpenManifest {
            path: self.plan.root.join(&self.plan.manifest.path),
            replacing: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Outcome {
    /// Nothing was written.
    Refused(&'static str),
    Stopped(Arc<Job>, Report),
    /// Every file is in place: what opening it comes to, and whether the folder
    /// holds nothing but what was written.
    Written(Arc<Job>, Box<Decision>, bool),
}

#[derive(Debug)]
pub(super) enum Attempt {
    Running { id: u64, root: PathBuf },
    Stopped(Arc<Job>, Report),
    Lost(PathBuf),
}

#[derive(Default)]
pub(super) struct Form {
    name: String,
    template: ProjectTemplate,
    catalog: Option<Arc<Catalog>>,
    /// Whether the stored catalog was looked for.
    looked: bool,
    /// The folders of the editor's own state, where no project is made.
    private: Vec<PathBuf>,
    /// The place as the fields were last checked, so that drawing reads nothing.
    checked: Option<Result<Target, Problem>>,
    attempt: Option<Attempt>,
    /// Why the last confirmation wrote nothing.
    refused: Option<&'static str>,
    issued: u64,
    /// The graph the published document is to be shown at.
    focus: Option<(DocumentId, GraphId)>,
}

impl Form {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub const fn template(&self) -> ProjectTemplate {
        self.template
    }

    pub const fn ready(&self) -> bool {
        self.catalog.is_some()
    }

    pub const fn looked(&self) -> bool {
        self.looked
    }

    pub const fn checked(&self) -> Result<&Target, Problem> {
        match &self.checked {
            Some(Ok(target)) => Ok(target),
            Some(Err(problem)) => Err(*problem),
            None => Err(Problem::NoName),
        }
    }

    pub const fn attempt(&self) -> Option<&Attempt> {
        self.attempt.as_ref()
    }

    pub const fn refused(&self) -> Option<&'static str> {
        self.refused
    }
}

impl Hub {
    pub(super) const fn form(&self) -> &Form {
        &self.form
    }

    /// Whether the files of a new or adopted project, or a project file, are
    /// being written.
    pub(in crate::studio) const fn publishing(&self) -> bool {
        matches!(self.form.attempt, Some(Attempt::Running { .. }))
            || self.choice.writing()
            || self.adoption.busy()
    }

    /// Say anew what the name and the location come to.
    pub(super) fn check_form(&mut self) {
        let form = &mut self.form;
        let parent = self.parent.as_deref();
        form.checked = Some(templates::target(&form.name, parent, &form.private));
        form.refused = None;
    }
}

struct Order {
    name: String,
    template: ProjectTemplate,
    parent: Option<PathBuf>,
    private: Vec<PathBuf>,
    catalog: Arc<Catalog>,
}

/// Make every byte of the project, with the place checked again, before any of
/// them is written.
fn prepared(order: &Order) -> Result<Job, &'static str> {
    let parent = order.parent.as_deref();
    let target =
        templates::target(&order.name, parent, &order.private).map_err(Problem::message)?;
    let classes = [Class {
        name: CONTROLLER,
        base: order.template.base(),
        ready: true,
    }];
    let file = Path::new(templates::DOCUMENT);
    let built = document::build(Some(&order.catalog), file, &classes)?;
    let body = built.body.map(|body| (built.id, body));
    let plan = templates::plan(target, order.template, &order.name, built.bytes)?;
    Ok(Job { plan, body })
}

/// Publish the plan of `job` and, once it is whole, ask the one resolution what
/// opening it comes to.
fn carried(job: Arc<Job>, records: &Records, before: Option<&Made>) -> Outcome {
    let report = publish::write(&Disk, &job.plan, records, before);
    if report.stopped.is_some() {
        return Outcome::Stopped(job, report);
    }
    let decision = resolve(job.request(), records, &AtomicBool::new(false));
    Outcome::Written(job, Box::new(decision), report.alone)
}

/// New Project for the machine interface: the same files, written the same
/// way, with nothing opened and no trust recorded. `state` is the folder of the
/// editor. The files that were written are answered, with the root of the
/// project.
pub(crate) fn new_project(
    (name, three): (&str, bool),
    parent: &Path,
    state: &Path,
) -> Result<(PathBuf, Vec<String>), String> {
    let journals = state.join("journals");
    let held = builder::last_stored(&state.join("build"), &AtomicBool::new(false));
    let catalog =
        held.ok_or("No catalog of the engine is stored: ask the engine first (sync_catalog)")?;
    let order = Order {
        name: String::from(name),
        template: match three {
            true => ProjectTemplate::Blank3D,
            false => ProjectTemplate::Blank2D,
        },
        parent: Some(parent.to_path_buf()),
        private: Vec::from([state.to_path_buf(), journals.clone()]),
        catalog: Arc::new(catalog.catalog),
    };
    let job = prepared(&order)?;
    let records = Records {
        journals: Some(journals),
        state: Some(state.to_path_buf()),
    };
    let report = publish::write(&Disk, &job.plan, &records, None);
    if let Some(stopped) = report.stopped {
        let at = crate::storage::display(&stopped.path);
        return Err([&at, ": ", &stopped.why].concat());
    }
    Ok((job.plan.root.clone(), report.published))
}

impl Studio {
    /// Show the form and read the stored catalog, which starts no engine.
    pub(super) fn open_form(&mut self) -> Task<Message> {
        self.show_step(Step::New);
        let journals = self.files.journals().map(Path::to_path_buf);
        let private = [self.state_folder(), journals];
        self.hub.form.private = private.into_iter().flatten().collect();
        self.hub.check_form();
        self.read_catalog()
    }

    fn read_catalog(&mut self) -> Task<Message> {
        let answer = |held| Action::Hub(HubMsg::Form(Msg::Catalog(held)));
        let Some(store) = self.build.store.clone() else {
            self.hub.form.looked = true;
            return Task::none();
        };
        self.background(answer(None), move || {
            let held = builder::last_stored(&store, &AtomicBool::new(false));
            answer(held.map(|held| Arc::new(held.catalog)))
        })
    }

    /// The engine described itself: the form that waited for that reads it.
    pub(in crate::studio) fn catalog_prepared(&mut self) -> Task<Message> {
        if self.hub.screen == Screen::Welcome(Step::New) && !self.hub.form.ready() {
            return self.read_catalog();
        }
        Task::none()
    }

    pub(super) fn form_message(&mut self, message: Msg) -> Task<Message> {
        match message {
            Msg::Name(name) => {
                self.hub.form.name = name;
                self.hub.check_form();
            }
            Msg::Template(template) => self.hub.form.template = template,
            Msg::Catalog(catalog) => {
                self.hub.form.looked = true;
                self.hub.form.catalog = catalog;
            }
            Msg::Create => return self.create_project(),
            Msg::Retry => return self.retry_project(),
            Msg::Revise => {
                self.hub.form.attempt = None;
                self.hub.check_form();
            }
            Msg::Done(id, outcome) => return self.project_written(id, outcome),
        }
        Task::none()
    }

    fn create_project(&mut self) -> Task<Message> {
        // A second press finds the attempt of the first.
        if self.hub.screen != Screen::Welcome(Step::New) || self.hub.form.attempt.is_some() {
            return Task::none();
        }
        self.hub.check_form();
        let form = &self.hub.form;
        let Some(catalog) = form.catalog.clone() else {
            return Task::none();
        };
        let root = match form.checked() {
            Ok(target) => target.root().to_path_buf(),
            Err(problem) => {
                self.status = problem.message();
                return Task::none();
            }
        };
        let order = Order {
            name: form.name.clone(),
            template: form.template,
            parent: self.hub.parent.clone(),
            private: form.private.clone(),
            catalog,
        };
        self.publication(root, move |records| match prepared(&order) {
            Ok(job) => carried(Arc::new(job), records, None),
            Err(why) => Outcome::Refused(why),
        })
    }

    fn retry_project(&mut self) -> Task<Message> {
        let Some(Attempt::Stopped(job, report)) = &self.hub.form.attempt else {
            return Task::none();
        };
        let (job, made) = (Arc::clone(job), report.made.clone());
        let root = job.plan.root.clone();
        self.publication(root, move |records| carried(job, records, Some(&made)))
    }

    fn publication(
        &mut self,
        root: PathBuf,
        work: impl FnOnce(&Records) -> Outcome + Send + 'static,
    ) -> Task<Message> {
        let Some(id) = self.hub.form.issued.checked_add(1) else {
            self.status = GraphError::Exhausted.message();
            return Task::none();
        };
        self.hub.form.issued = id;
        self.hub.form.refused = None;
        self.hub.form.attempt = Some(Attempt::Running { id, root });
        self.hub.screen = Screen::Welcome(Step::Publishing);
        self.status = "Writing the new project…";
        let records = self.records();
        let done = move |outcome| Action::Hub(HubMsg::Form(Msg::Done(id, outcome)));
        self.background(done(None), move || done(Some(Arc::new(work(&records)))))
    }

    fn project_written(&mut self, id: u64, outcome: Option<Arc<Outcome>>) -> Task<Message> {
        let root = match &self.hub.form.attempt {
            Some(Attempt::Running { id: held, root }) if *held == id => root.clone(),
            _ => return Task::none(),
        };
        self.hub.form.attempt = None;
        self.hub.screen = Screen::Welcome(Step::New);
        let Some(outcome) = outcome else {
            self.hub.form.attempt = Some(Attempt::Lost(root));
            self.status = UNREPORTED;
            return Task::none();
        };
        match Arc::unwrap_or_clone(outcome) {
            Outcome::Refused(why) => {
                self.hub.check_form();
                self.hub.form.refused = Some(why);
                self.status = why;
            }
            Outcome::Stopped(job, report) => {
                self.hub.form.attempt = Some(Attempt::Stopped(job, report));
                self.status = STOPPED;
            }
            Outcome::Written(job, decision, alone) => {
                self.hub.form.focus = job.body;
                self.hub.form.name.clear();
                self.hub.form.checked = None;
                self.hub.asked = Some(job.request());
                return match *decision {
                    // Only a folder that holds nothing else is trusted unasked.
                    Decision::Open(candidate, loaded) if alone => {
                        self.enter_project(candidate, Some(loaded), Consent::Trust)
                    }
                    decision => self.decided(None, decision),
                };
            }
        }
        Task::none()
    }

    /// Show the body the published document was made with, once it is open.
    pub(super) fn show_body(&mut self, document: DocumentId) {
        let focus = self.hub.form.focus;
        let Some((_, graph)) = focus.filter(|(wanted, _)| *wanted == document) else {
            return;
        };
        self.hub.form.focus = None;
        let mut held = self.workspace.documents().iter();
        let key = held.find(|held| held.id() == document).map(Document::key);
        if let Some(key) = key {
            self.workspace.activate(key);
            self.workspace.open(self.workspace.active.on(graph));
            self.refresh_selection();
        }
    }
}
