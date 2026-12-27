//! Setting the machine up once the user consents, and proving that what it
//! then builds runs in the engine. Only fixed commands are run, with their
//! arguments apart, and nothing of the user's configuration is changed.

use super::findings::{Component, Finding, FindingKind, Refusal};
use super::linker::target;
use super::{Engine, Private, TARGET, Tools, last_words, toolchain};
use crate::install::install;
use crate::run::{capture, follow};
use crate::store::{Profile, Store, StoreError, lock_of};
use compiler::Generated;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// How long a download may take.
const DOWNLOADING: Duration = Duration::from_secs(30 * 60);
/// How long the engine may take to load a library and answer.
const ANSWERING: Duration = Duration::from_secs(120);

/// What the editor can set up itself; everything else is an official
/// installer the user runs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    Toolchain,
    Dependencies,
}

impl Step {
    /// What this step runs, as the user is shown it before consenting.
    pub const fn command_line(self) -> &'static str {
        match self {
            Self::Toolchain => concat!(
                "rustup toolchain install 1.100.1-",
                target!(),
                " --profile minimal --no-self-update"
            ),
            Self::Dependencies => concat!("cargo fetch --locked --target ", target!()),
        }
    }
}

fn failed(component: Component, what: &str, said: &str) -> StoreError {
    let why = [what, ": ", last_words(said)].concat();
    StoreError::Environment(vec![Finding::new(component, FindingKind::Unusable, why)])
}

/// Write the game crate of `generated`, the cores it links beside it, with the
/// lockfile approved for it into `dir`.
pub(super) fn lay_out(generated: &Generated, dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir.join("src"))?;
    for file in generated.files.iter().chain(&generated.cores) {
        let at = dir.join(&file.path);
        if let Some(folder) = at.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(at, &file.text)?;
    }
    fs::write(dir.join("Cargo.lock"), lock_of(generated))
}

/// Run one consented `step`, telling `said` each line it writes. `generated` is
/// a game crate that names the approved dependencies.
pub fn set_up(
    step: Step,
    root: &Path,
    generated: &Generated,
    cancel: &AtomicBool,
    said: &mut dyn FnMut(&str),
) -> Result<(), StoreError> {
    let mut told = String::new();
    let mut heard = |line: &str| {
        told.push_str(line);
        told.push('\n');
        said(line);
    };
    let (command, component) = match step {
        Step::Toolchain => {
            let rustup = toolchain::rustup().ok_or_else(|| {
                let why = "rustup";
                let lack = Finding::new(Component::Rustup, FindingKind::Missing, why);
                StoreError::Environment(vec![lack])
            })?;
            let mut command = Command::new(rustup);
            // What was shown before consenting is what runs.
            command.args(step.command_line().split(' ').skip(1));
            (command, Component::Rust)
        }
        Step::Dependencies => {
            fs::create_dir_all(root)?;
            let tools = Tools::current(root, cancel)?;
            let private = Private::new(root)?;
            lay_out(generated, &private.0)?;
            let fetch = ["fetch", "--locked", "--target", TARGET];
            let command = tools.cargo(&private.0, &fetch);
            let exited = follow(command, cancel, DOWNLOADING, &mut heard)?;
            if fs::read(private.0.join("Cargo.lock"))? != lock_of(generated).as_bytes() {
                return Err(StoreError::Refused(
                    "fetching changed the approved lockfile",
                ));
            }
            return match exited {
                true => Ok(()),
                false => Err(failed(Component::Dependencies, "cargo fetch failed", &told)),
            };
        }
    };
    if follow(command, cancel, DOWNLOADING, &mut heard)? {
        Ok(())
    } else {
        Err(failed(
            component,
            "rustup could not install the toolchain",
            &told,
        ))
    }
}

/// Build `generated`, load it in a disposable project of the engine and call
/// `Functions.<method>()`, which must answer `expected`. What identifies the
/// environment that did it is returned: only this verifies authoring.
pub fn prove(
    root: &Path,
    engine: &Path,
    generated: &Generated,
    method: &str,
    expected: &str,
    cancel: &AtomicBool,
) -> Result<String, StoreError> {
    if method.is_empty()
        || !method
            .chars()
            .all(|held| held.is_ascii_alphanumeric() || held == '_')
    {
        return Err(StoreError::Refused("a method name that cannot be called"));
    }
    let store = Store::open(root)?.with_engine(engine.to_path_buf());
    let built = store.build(generated, Profile::Debug, cancel)?;
    let consumer = Private::new(root)?;
    install(&built.generation, &consumer.0)?;
    crate::development::lay_out(&consumer.0, &[crate::install::RESOURCE])?;
    fs::write(consumer.0.join("proof.txt"), method)?;
    let engine = Engine::capture(Some(engine), cancel)?;
    let mut command = Command::new(&engine.path);
    command.args(crate::development::arguments(
        &consumer.0,
        crate::development::Operation::Proof,
    ));
    let answer = capture(command, cancel, ANSWERING)?;
    let wanted = ["PROOF ", expected].concat();
    if !answer.success || !answer.stdout.lines().any(|line| line.trim() == wanted) {
        let said = [answer.stdout.as_str(), &answer.stderr].concat();
        return Err(StoreError::Rejected(last_words(&said).to_string()));
    }
    identity(root, &engine, cancel).map_err(StoreError::from)
}

/// What identifies the environment of this moment.
fn identity(root: &Path, engine: &Engine, cancel: &AtomicBool) -> Result<String, Refusal> {
    let tools = Tools::current(root, cancel)?;
    Ok([tools.text.as_str(), "engine ", &engine.text()].concat())
}
