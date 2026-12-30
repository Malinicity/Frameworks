//! What is admitted to be built, under the trust of the headless commands, and
//! why work that was admitted did not end.

use super::access::Workspace;
use super::contract::{Code, Refusal};
use super::project::going_on;
use crate::headless;
use crate::studio::{self, Consent, Making};
use builder::Profile;
use std::path::PathBuf;

/// What the headless commands admit to be built, under their trust: the stored
/// grant of the project, or `--trust` for this invocation.
pub(super) fn admitted(workspace: &Workspace, profile: Profile) -> Result<Making, Refusal> {
    let toolchain = workspace.toolchain();
    let Some(godot) = toolchain.godot.clone() else {
        let why = "The command was not given the engine with --godot";
        return Err(Refusal::new(Code::NotFound, why));
    };
    let asked = headless::Asked {
        project: Some(workspace.folder().path().to_path_buf()),
        godot: Some(godot),
        profile: Some(profile),
        trust: toolchain.trust,
        ..headless::Asked::default()
    };
    let making = headless::making(&asked, toolchain.preferences.clone()).map_err(|why| {
        let code = if why == headless::STRANGER {
            Code::Untrusted
        } else {
            Code::NotFound
        };
        Refusal::new(code, why)
    })?;
    #[cfg(test)]
    let making = match &toolchain.state {
        Some(state) => Making {
            state: state.clone(),
            ..making
        },
        None => making,
    };
    Ok(making)
}

const NO_STATE: &str = "There is no state folder of the editor";

/// The folder of the editor, which holds its journals and records.
#[cfg(not(test))]
pub(super) fn state(_workspace: &Workspace) -> Result<PathBuf, Refusal> {
    let held = crate::storage::draft::directory();
    let held = held.and_then(|held| held.parent().map(PathBuf::from));
    held.ok_or_else(|| Refusal::new(Code::NotFound, NO_STATE))
}

/// A test has a folder of its own and never that of the editor.
#[cfg(test)]
pub(super) fn state(workspace: &Workspace) -> Result<PathBuf, Refusal> {
    let held = workspace.toolchain().state.clone();
    held.ok_or_else(|| Refusal::new(Code::NotFound, NO_STATE))
}

/// Where the journals of saves of several documents are.
pub(super) fn journals(workspace: &Workspace) -> Result<PathBuf, Refusal> {
    let journals = state(workspace)?.join("journals");
    std::fs::create_dir_all(&journals).map_err(|error| {
        let why = [
            "The folder of journals cannot be made: ",
            &error.to_string(),
        ];
        Refusal::new(Code::WriteFailed, why.concat())
    })?;
    Ok(journals)
}

/// The answer a request gives to the changes of the scenes: the digest that the
/// refusal listing them gave.
pub(super) fn consent(digest: Option<String>) -> Consent {
    digest.map_or(Consent::Unasked, Consent::Listed)
}

/// Why work that was admitted did not end: cancelled, no longer trusted or
/// failed, in that order.
pub(super) fn stopped(workspace: &Workspace, making: &Making, why: String) -> Refusal {
    if let Err(cancelled) = going_on(workspace) {
        return cancelled;
    }
    let preferences = workspace.toolchain().preferences.clone();
    let withdrawn =
        making.warrant.is_some() && studio::granted(preferences, &making.project).is_none();
    if withdrawn {
        return Refusal::new(Code::Untrusted, why);
    }
    match studio::listed_changes(&why) {
        Some(digest) => unaccepted(&making.consent, digest, &why),
        None => Refusal::new(code_of(&why), why),
    }
}

/// A project another session owns is busy: nothing of it failed to build.
fn code_of(why: &str) -> Code {
    if why.contains(builder::OWNED_ELSEWHERE) {
        Code::InUse
    } else {
        Code::BuildFailed
    }
}

/// The scenes need changes the request did not accept: none, or those of a list
/// that is no longer what would change.
fn unaccepted(consent: &Consent, digest: &str, why: &str) -> Refusal {
    let stale = matches!(consent, Consent::Listed(seen) if seen != digest);
    let code = if stale {
        Code::StaleRevision
    } else {
        Code::ConfirmationRequired
    };
    let here = [
        "\nIn this interface that is the parameter accept_changes, given as \"",
        digest,
        "\".",
    ]
    .concat();
    Refusal::new(code, [why, &here].concat()).listing(digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_another_session_owns_is_in_use_not_a_broken_build()
    -> Result<(), Box<dyn std::error::Error>> {
        let name = ["fw-owned-", &std::process::id().to_string()].concat();
        let root = std::env::temp_dir().join(name);
        let project = root.join("game");
        std::fs::create_dir_all(&project)?;
        std::fs::write(project.join("project.godot"), "")?;
        let generation = studio::written_generation(&root.join("store"))?;
        builder::install(&generation, &project)?;
        // Another session holds the project while this one installs into it.
        let lock = project.join("frameworks_generated").join("state");
        let lock = std::fs::File::options()
            .write(true)
            .open(lock.join("lock"))?;
        lock.try_lock()?;
        let said = builder::install(&generation, &project).map(drop);
        drop((lock, generation));
        std::fs::remove_dir_all(&root)?;
        let why = said.err().ok_or("it installed into an owned project")?;
        let why = ["Install: ", &why.to_string()].concat();
        assert_eq!(code_of(&why), Code::InUse, "{why}");
        assert_eq!(code_of("error[E0308]: mismatched types"), Code::BuildFailed);
        Ok(())
    }

    #[test]
    fn a_list_that_is_no_longer_the_one_accepted_is_refused_as_stale() {
        let listed = |held: &str| Consent::Listed(String::from(held));
        for (consent, code) in [
            (Consent::Unasked, Code::ConfirmationRequired),
            (listed("7"), Code::ConfirmationRequired),
            (listed("6"), Code::StaleRevision),
        ] {
            let refusal = unaccepted(&consent, "7", "Why");
            assert_eq!(refusal.code, code);
            let said = refusal.json();
            assert_eq!(said.get("changes").and_then(builder::Json::text), Some("7"));
        }
    }
}
