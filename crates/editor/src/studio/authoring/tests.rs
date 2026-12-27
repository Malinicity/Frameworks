//! The setup's state, driven by the answers its workers would give.

use super::{Msg, Phase, diagnostics, message};
use crate::studio::privacy::Identity;
use crate::studio::{Message, Studio};
use builder::{CheckReport, Component, Finding, FindingKind};
use visual::graph::GraphError;

type Outcome = Result<(), &'static str>;

fn studio() -> Result<Studio, &'static str> {
    let mut studio = Studio::new().map_err(GraphError::message)?;
    studio.workspace.create().map_err(GraphError::message)?;
    Ok(studio)
}

fn finding(component: Component, kind: FindingKind) -> Finding {
    Finding {
        component,
        kind,
        detail: String::from("what was found"),
    }
}

fn lacking(component: Component, kind: FindingKind) -> CheckReport {
    CheckReport {
        findings: vec![finding(component, kind)],
        ..CheckReport::default()
    }
}

fn validated() -> CheckReport {
    CheckReport {
        identity: Some(String::from("environment one")),
        ..CheckReport::default()
    }
}

fn send(studio: &mut Studio, msg: Msg) {
    drop(studio.update(Message::Authoring(msg)));
}

/// Start a check without running its worker, and answer it with `report`.
fn checked(studio: &mut Studio, report: CheckReport) -> Result<u64, &'static str> {
    let check = studio.check_environment().ok_or("no check started")?;
    let token = check.token();
    drop(studio.environment_checked(token, Ok(report)));
    Ok(token)
}

#[test]
fn nothing_is_installed_without_consent() -> Outcome {
    let mut studio = studio()?;
    checked(&mut studio, lacking(Component::Rust, FindingKind::Missing))?;
    assert!(matches!(studio.authoring.phase, Phase::NeedsAction(_)));
    send(&mut studio, Msg::Consent);
    assert!(matches!(studio.authoring.phase, Phase::NeedsAction(_)));
    send(&mut studio, Msg::SetUp);
    assert!(matches!(studio.authoring.phase, Phase::AwaitingConsent(_)));
    assert!(!studio.authoring.installing());
    send(&mut studio, Msg::Decline);
    assert!(matches!(studio.authoring.phase, Phase::NeedsAction(_)));
    Ok(())
}

#[test]
fn an_answer_for_an_older_request_changes_nothing() -> Outcome {
    let mut studio = studio()?;
    let old = studio.check_environment().ok_or("no check")?.token();
    send(&mut studio, Msg::Cancel);
    assert!(matches!(studio.authoring.phase, Phase::Canceled));
    let new = studio.check_environment().ok_or("no second check")?.token();
    drop(studio.environment_checked(old, Ok(validated())));
    assert!(matches!(studio.authoring.phase, Phase::Checking(held) if held == new));
    Ok(())
}

#[test]
fn ready_is_said_only_after_the_proof_in_the_same_environment() -> Outcome {
    let mut studio = studio()?;
    let token = checked(&mut studio, validated())?;
    assert!(matches!(studio.authoring.phase, Phase::Verifying(held) if held == token));
    studio.environment_proven(token, Ok(String::from("environment one")));
    assert!(matches!(studio.authoring.phase, Phase::Ready(_)));

    let token = checked(&mut studio, validated())?;
    studio.environment_proven(token, Ok(String::from("environment two")));
    assert!(matches!(studio.authoring.phase, Phase::Failed(_)));
    Ok(())
}

#[test]
fn an_installation_holds_native_builds_until_its_worker_answers() -> Outcome {
    let mut studio = studio()?;
    checked(
        &mut studio,
        lacking(Component::Dependencies, FindingKind::Missing),
    )?;
    send(&mut studio, Msg::SetUp);
    let install = studio.begin_setup().ok_or("nothing to install")?;
    let token = install.token();
    assert!(studio.authoring.installing());
    assert!(
        studio.admit(true).is_none(),
        "a build started while installing"
    );
    assert!(studio.admit(false).is_some(), "compiling was blocked");
    send(&mut studio, Msg::Cancel);
    assert!(
        studio.authoring.installing(),
        "the process may still be running"
    );
    assert!(studio.begin_setup().is_none());
    assert!(studio.check_environment().is_none());
    drop(studio.setup_ended(token, Err(String::from("stopped"))));
    assert!(matches!(studio.authoring.phase, Phase::Canceled));
    Ok(())
}

#[test]
fn what_is_copied_hides_the_user_folder_and_keeps_the_findings() {
    let mut report = lacking(Component::Linker, FindingKind::Missing);
    report.findings.push(Finding {
        component: Component::Cargo,
        kind: FindingKind::Unusable,
        detail: String::from("/home/ada/.cargo/config.toml sets env.LIBRARY_PATH"),
    });
    let copied = diagnostics(&report, &Identity::new("/home/ada", "ada"));
    assert!(!copied.contains("ada"), "{copied}");
    assert!(
        copied.contains("~/.cargo/config.toml sets env.LIBRARY_PATH"),
        "{copied}"
    );
    assert!(copied.contains("what was found"), "{copied}");
}

#[test]
fn what_is_copied_carries_no_secret_however_the_tool_wrote_it() {
    let mut report = lacking(Component::Dependencies, FindingKind::Missing);
    report.findings[0].detail = String::from(concat!(
        "/HOME/ADA/.cargo/registry is locked; ",
        "failed to fetch `https://ada:s3cret@example.test/index`",
    ));
    let copied = diagnostics(&report, &Identity::new("/home/ada/", "ada"));
    assert!(!copied.to_lowercase().contains("ada"), "{copied}");
    assert!(!copied.contains("s3cret"), "{copied}");
    assert!(copied.contains("~/.cargo/registry is locked"), "{copied}");
    assert!(
        copied.contains("https://***@example.test/index"),
        "{copied}"
    );
}

#[test]
fn what_is_copied_names_no_user_and_keeps_the_words_that_hold_the_name() {
    let mut report = lacking(Component::Cargo, FindingKind::Unusable);
    report.findings[0].detail = String::from("/mnt/Ed/target is owned by ed and was edited");
    let copied = diagnostics(&report, &Identity::new("/home/ed", "ed"));
    assert!(
        copied.contains("/mnt/$USER/target is owned by $USER and was edited"),
        "{copied}"
    );
}

#[test]
fn what_is_copied_hides_a_home_outside_ascii() {
    let mut report = lacking(Component::Cargo, FindingKind::Unusable);
    report.findings[0].detail = String::from("/home/añá/.cargo/config.toml is unreadable");
    let copied = diagnostics(&report, &Identity::new("/home/añá", "añá"));
    assert!(!copied.contains("añá"), "{copied}");
    assert!(
        copied.contains("~/.cargo/config.toml is unreadable"),
        "{copied}"
    );
}

#[test]
fn a_verification_holds_native_builds_and_a_build_holds_a_check() -> Outcome {
    let mut studio = studio()?;
    let token = checked(&mut studio, validated())?;
    assert!(matches!(studio.authoring.phase, Phase::Verifying(held) if held == token));
    assert!(
        studio.admit(true).is_none(),
        "a build started while verifying"
    );
    studio.environment_proven(token, Ok(String::from("environment one")));
    assert!(studio.admit(false).is_some(), "compiling was blocked");
    assert!(
        studio.check_environment().is_none(),
        "a check started during a build"
    );
    Ok(())
}

#[test]
fn every_lack_is_told_in_its_own_words() {
    let told = |component, kind| message(&finding(component, kind));
    assert_eq!(
        told(Component::Rust, FindingKind::Missing),
        "Rust is required to turn your graph into a native library."
    );
    assert_eq!(
        told(Component::Cargo, FindingKind::Incompatible),
        "This graph requires Rust and Cargo 1.100.1 for Linux x86_64."
    );
    assert_eq!(
        told(Component::Linker, FindingKind::Missing),
        "The C compiler and linker are missing: install gcc with your package manager. Your graph has not been changed."
    );
    assert_eq!(
        told(Component::Linker, FindingKind::Unusable),
        "The native linker could not build a test program."
    );
    assert_eq!(
        told(Component::SystemLibraries, FindingKind::Incompatible),
        "The C runtime development files needed to link your game library are missing or incomplete: install glibc with your package manager."
    );
    assert_eq!(
        told(Component::Godot, FindingKind::Incompatible),
        "Select a Godot 4.8 stable editor executable."
    );
    assert_eq!(
        told(Component::Dependencies, FindingKind::Missing),
        "Required build dependencies are not available offline."
    );
    assert_eq!(
        told(Component::Disk, FindingKind::InsufficientSpace),
        "There is not enough free space for authoring."
    );
    assert_eq!(
        told(Component::ExportTemplates, FindingKind::Missing),
        "Export templates for this Godot version are missing."
    );
}

mod with_engine;

#[test]
fn a_build_stopped_by_the_machine_is_no_longer_ready() -> Outcome {
    let mut studio = studio()?;
    let token = checked(&mut studio, validated())?;
    studio.environment_proven(token, Ok(String::from("environment one")));
    assert!(matches!(studio.authoring.phase, Phase::Ready(_)));
    let lack = finding(Component::Linker, FindingKind::Missing);
    studio.authoring.lacked(&[]);
    assert!(matches!(studio.authoring.phase, Phase::Ready(_)));
    studio.authoring.lacked(&[lack]);
    let listed = |held: &CheckReport| held.findings.len() == 1;
    assert!(matches!(&studio.authoring.phase, Phase::NeedsAction(held) if listed(held)));
    Ok(())
}

#[test]
fn what_was_agreed_to_is_recorded_with_its_version() -> Outcome {
    let mut studio = studio()?;
    checked(&mut studio, lacking(Component::Rust, FindingKind::Missing))?;
    send(&mut studio, Msg::SetUp);
    studio.build.store = Some(std::path::PathBuf::from("unused"));
    // The worker is made and never run: nothing is installed.
    let _held = studio.begin_setup().ok_or("no setup started")?;
    let agreed = "Agreed: rustup toolchain install 1.100.1-x86_64-unknown-linux-gnu --profile minimal --no-self-update";
    let said = &studio.authoring.said;
    assert!(said.iter().any(|line| line == agreed), "{said:?}");
    Ok(())
}
