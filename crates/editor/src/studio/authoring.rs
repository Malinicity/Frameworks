//! Whether this machine can author a game library, asked and set up from the
//! preferences. One state holds it, every answer carries the token of the
//! request it answers, and nothing is installed without consent.

mod installer;
mod told;
mod work;
pub(crate) use installer::run as requirements;

use super::{Message, Studio};
use crate::studio::privacy::Identity;
use crate::studio::settings::ENGINE_FIELD;
use builder::{CheckReport, Component, Finding, FindingKind, Step};
use iced::Task;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
pub(in crate::studio) use told::{diagnostics, label, message};
#[cfg(test)]
pub(in crate::studio) use work::proof;
pub(in crate::studio) use work::{Check, Install, Proof};

/// How many lines of what a setup wrote are kept.
const SAID: usize = 200;

/// An official page where the user installs what the editor cannot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Rustup,
    BuildTools,
    Godot,
    RustLicense,
    BuildToolsTerms,
    Source,
}

/// Hand an address or a file to what the desktop opens it with.
pub(super) fn open_outside(target: impl AsRef<std::ffi::OsStr>) -> bool {
    let opener = std::process::Command::new("explorer.exe")
        .arg(target)
        .spawn();
    opener.is_ok()
}

impl Page {
    pub(in crate::studio) const fn url(self) -> &'static str {
        match self {
            Self::Rustup => "https://rustup.rs/",
            Self::BuildTools => "https://visualstudio.microsoft.com/downloads/",
            Self::Godot => "https://godotengine.org/download/windows/",
            Self::RustLicense => "https://www.rust-lang.org/policies/licenses",
            Self::BuildToolsTerms => "https://visualstudio.microsoft.com/license-terms/",
            Self::Source => "https://github.com/Malinicity/Frameworks",
        }
    }
}

/// The operation a build stopped by the machine was for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::studio) enum Blocked {
    Run,
    Build,
}

impl Blocked {
    pub(in crate::studio) const fn waits(self) -> &'static str {
        match self {
            Self::Run => "Run is waiting for this environment",
            Self::Build => "Build is waiting for this environment",
        }
    }
}

/// What consent is asked for.
#[derive(Clone, Debug)]
pub struct Plan {
    pub steps: Vec<Step>,
    pub report: CheckReport,
}

#[derive(Clone, Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Checking(u64),
    NeedsAction(CheckReport),
    AwaitingConsent(Plan),
    Installing(u64, Component),
    Verifying(u64),
    Ready(CheckReport),
    Failed(CheckReport),
    Canceled,
}

#[derive(Clone, Debug)]
pub enum Msg {
    /// Open the preferences and check.
    Open,
    Check,
    Checked(u64, Box<Result<CheckReport, String>>),
    SetUp,
    Consent,
    Decline,
    Began(u64, Component),
    Said(u64, String),
    Installed(u64, Result<(), String>),
    Proven(u64, Result<String, String>),
    Cancel,
    Details,
    CopyDiagnostics,
    Visit(Page),
    /// Put the cursor in the engine's field.
    SelectEngine,
}

#[derive(Default)]
pub struct State {
    pub(in crate::studio) phase: Phase,
    token: u64,
    cancel: Arc<AtomicBool>,
    /// The check being verified, until its proof answers.
    checked: Option<CheckReport>,
    pub(in crate::studio) said: Vec<String>,
    pub(in crate::studio) details: bool,
    /// What was asked when a build said the machine lacks something.
    pub(in crate::studio) blocked: Option<Blocked>,
}

impl State {
    /// Whether a setup process may be running: no other may start, nor a
    /// native build.
    pub(in crate::studio) const fn installing(&self) -> bool {
        matches!(self.phase, Phase::Installing(..))
    }

    /// What the last check of the environment answered; none until one ran.
    pub(in crate::studio) const fn ready(&self) -> Option<bool> {
        if self.blocked.is_some() {
            return Some(false);
        }
        match self.phase {
            Phase::Ready(_) => Some(true),
            Phase::NeedsAction(_) | Phase::Failed(_) => Some(false),
            _ => None,
        }
    }

    /// Whether a setup or its verification is using the build folder.
    pub(in crate::studio) const fn holds_builds(&self) -> bool {
        matches!(self.phase, Phase::Installing(..) | Phase::Verifying(_))
    }

    /// A build found the machine short: what was verified no longer holds.
    pub(in crate::studio) fn lacked(&mut self, findings: &[Finding]) {
        if let Phase::Ready(report) = &self.phase
            && !findings.is_empty()
        {
            let mut report = report.clone();
            report.findings = findings.to_vec();
            self.phase = Phase::NeedsAction(report);
        }
    }

    pub(in crate::studio) const fn busy(&self) -> bool {
        matches!(
            self.phase,
            Phase::Checking(_) | Phase::Installing(..) | Phase::Verifying(_)
        )
    }

    /// A new request: its token and its cancellation.
    fn next(&mut self) -> (u64, Arc<AtomicBool>) {
        self.cancel.store(true, Ordering::Release);
        self.cancel = Arc::new(AtomicBool::new(false));
        self.token = self.token.wrapping_add(1);
        (self.token, Arc::clone(&self.cancel))
    }

    fn say(&mut self, line: String) {
        if self.said.len() >= SAID {
            self.said.remove(0);
        }
        self.said.push(line);
    }

    /// What was checked before the preferences named another engine no longer
    /// says anything.
    pub(in crate::studio) fn forget(&mut self) {
        if !self.installing() {
            self.cancel.store(true, Ordering::Release);
            self.phase = Phase::Idle;
        }
    }
}

/// The steps the editor can run for what `report` lacks.
fn steps(report: &CheckReport) -> Vec<Step> {
    let lacks = |component: Component| {
        report
            .findings
            .iter()
            .any(|held| held.component == component)
    };
    let mut steps = Vec::new();
    let toolchain = report.findings.iter().any(|held| {
        matches!(held.component, Component::Rust | Component::Cargo)
            && matches!(held.kind, FindingKind::Missing | FindingKind::Incompatible)
    });
    if toolchain && !lacks(Component::Rustup) {
        steps.push(Step::Toolchain);
    }
    if lacks(Component::Dependencies) {
        steps.push(Step::Dependencies);
    }
    steps
}

/// A report of one failure of the setup itself.
fn failure(component: Component, detail: String) -> CheckReport {
    CheckReport {
        findings: vec![Finding {
            component,
            kind: FindingKind::Unverified,
            detail,
        }],
        ..CheckReport::default()
    }
}

impl Studio {
    pub(super) fn authoring_message(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Open => {
                let opened = self.open_settings();
                let check = self
                    .check_environment()
                    .map_or_else(Task::none, Check::spawn);
                return Task::batch([opened, check]);
            }
            Msg::Check => {
                return self
                    .check_environment()
                    .map_or_else(Task::none, Check::spawn);
            }
            Msg::Checked(token, report) => {
                return self
                    .environment_checked(token, *report)
                    .map_or_else(Task::none, Proof::spawn);
            }
            Msg::SetUp => {
                if let Phase::NeedsAction(report) = &self.authoring.phase {
                    let steps = steps(report);
                    if steps.is_empty() {
                        self.status = "Install what is missing from its page, then check again";
                    } else {
                        let report = report.clone();
                        self.authoring.phase = Phase::AwaitingConsent(Plan { steps, report });
                    }
                }
            }
            Msg::Consent => return self.begin_setup().map_or_else(Task::none, Install::spawn),
            Msg::Decline => {
                if let Phase::AwaitingConsent(plan) = &self.authoring.phase {
                    self.authoring.phase = Phase::NeedsAction(plan.report.clone());
                }
            }
            Msg::Began(token, component) => {
                if let Phase::Installing(held, shown) = &mut self.authoring.phase
                    && *held == token
                {
                    *shown = component;
                }
            }
            Msg::Said(token, line) => {
                if token == self.authoring.token {
                    self.authoring.say(line);
                }
            }
            Msg::Installed(token, result) => {
                return self
                    .setup_ended(token, result)
                    .map_or_else(Task::none, Check::spawn);
            }
            Msg::Proven(token, result) => self.environment_proven(token, result),
            Msg::Cancel => self.cancel_setup(),
            Msg::Details => self.authoring.details = !self.authoring.details,
            Msg::CopyDiagnostics => {
                if let Phase::NeedsAction(report) | Phase::Failed(report) | Phase::Ready(report) =
                    &self.authoring.phase
                {
                    let user = Identity::of_session();
                    return iced::clipboard::write(diagnostics(report, &user));
                }
            }
            // The hub shows this state without the field, which is in the preferences.
            Msg::SelectEngine => {
                let opened = self.open_settings();
                return opened.chain(iced::widget::operation::focus(ENGINE_FIELD));
            }
            Msg::Visit(page) => {
                if !open_outside(page.url()) {
                    self.status = "The page could not be opened";
                }
            }
        }
        Task::none()
    }

    pub(in crate::studio) fn check_environment(&mut self) -> Option<Check> {
        if self.authoring.busy() {
            return None;
        }
        if self.build.building() {
            self.status = "A build is running · check again when it is done";
            return None;
        }
        let Some(root) = self.build.store.clone() else {
            self.status = "No state folder to check in";
            return None;
        };
        let (token, cancel) = self.authoring.next();
        self.authoring.phase = Phase::Checking(token);
        Some(Check::new(token, root, self.prefs.engine.clone(), cancel))
    }

    /// Take a finished check. A validated environment is then verified.
    pub(in crate::studio) fn environment_checked(
        &mut self,
        token: u64,
        report: Result<CheckReport, String>,
    ) -> Option<Proof> {
        if !matches!(self.authoring.phase, Phase::Checking(held) if held == token) {
            return None;
        }
        let report = match report {
            Ok(report) => report,
            Err(why) => {
                self.authoring.phase = Phase::Failed(failure(Component::Rust, why));
                return None;
            }
        };
        let Some(root) = self.build.store.clone().filter(|_| report.ready()) else {
            self.authoring.phase = Phase::NeedsAction(report);
            return None;
        };
        if self.build.building() {
            self.authoring.phase = Phase::Idle;
            self.status = "A build is running · check again when it is done";
            return None;
        }
        self.authoring.phase = Phase::Verifying(token);
        self.authoring.checked = Some(report);
        let cancel = Arc::clone(&self.authoring.cancel);
        Some(Proof::new(token, root, self.prefs.engine.clone(), cancel))
    }

    pub(in crate::studio) fn environment_proven(
        &mut self,
        token: u64,
        result: Result<String, String>,
    ) {
        if !matches!(self.authoring.phase, Phase::Verifying(held) if held == token) {
            return;
        }
        let checked = self.authoring.checked.take();
        self.authoring.phase = match (checked, result) {
            (Some(report), Ok(identity)) if report.identity.as_deref() == Some(&identity) => {
                self.authoring.blocked = None;
                Phase::Ready(report)
            }
            (_, Ok(_)) => {
                let why = String::from("the environment changed while it was verified");
                Phase::Failed(failure(Component::Rust, why))
            }
            (_, Err(why)) => Phase::Failed(failure(Component::Godot, why)),
        };
    }

    pub(in crate::studio) fn begin_setup(&mut self) -> Option<Install> {
        let Phase::AwaitingConsent(plan) = &self.authoring.phase else {
            return None;
        };
        let Some(root) = self.build.store.clone() else {
            self.status = "No state folder to set up in";
            return None;
        };
        let steps = plan.steps.clone();
        let component = steps.first().map(|step| work::installs(*step))?;
        self.authoring.said.clear();
        // The record of what was agreed to, for this setup only.
        for step in &steps {
            let agreed = ["Agreed: ", step.command_line()].concat();
            self.authoring.said.push(agreed);
        }
        let (token, cancel) = self.authoring.next();
        self.authoring.phase = Phase::Installing(token, component);
        Some(Install::new(token, root, steps, cancel))
    }

    /// Take the end of a setup. Its result is checked again.
    pub(in crate::studio) fn setup_ended(
        &mut self,
        token: u64,
        result: Result<(), String>,
    ) -> Option<Check> {
        if !matches!(self.authoring.phase, Phase::Installing(held, _) if held == token) {
            return None;
        }
        if self.authoring.cancel.load(Ordering::Acquire) {
            self.authoring.phase = Phase::Canceled;
            return None;
        }
        match result {
            Ok(()) => {
                self.authoring.phase = Phase::Idle;
                self.check_environment()
            }
            Err(why) => {
                self.authoring.phase = Phase::Failed(failure(Component::Rust, why));
                None
            }
        }
    }

    fn cancel_setup(&mut self) {
        match &self.authoring.phase {
            // The process is asked to stop; it is over when its worker says so.
            Phase::Installing(..) => self.authoring.cancel.store(true, Ordering::Release),
            Phase::Checking(_) | Phase::Verifying(_) => {
                self.authoring.cancel.store(true, Ordering::Release);
                self.authoring.phase = Phase::Canceled;
            }
            Phase::AwaitingConsent(plan) => {
                self.authoring.phase = Phase::NeedsAction(plan.report.clone());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
