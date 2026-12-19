//! Authoring proven on this machine, with its toolchain and the engine.
//! `cargo xtask visual` declares that it does not run Godot and leaves this
//! module out; `test` and `verify` run it.

use super::{Outcome, studio};
use crate::studio::authoring::Phase;
use std::path::Path;

/// The check validates, the proof builds, loads and calls a library, and only
/// then is the environment said to be ready.
#[test]
fn this_machine_is_ready_only_after_its_library_answers() -> Outcome {
    let state = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/editor-authoring");
    let mut studio = studio()?;
    studio.build.store = Some(std::path::absolute(state).map_err(|_| "no state folder")?);
    let check = studio.check_environment().ok_or("no check started")?;
    let token = check.token();
    let report = check.run();
    let proof = studio
        .environment_checked(token, report)
        .ok_or("the environment was not validated")?;
    assert!(matches!(studio.authoring.phase, Phase::Verifying(_)));
    studio.environment_proven(token, proof.run());
    assert!(
        matches!(studio.authoring.phase, Phase::Ready(_)),
        "{:?}",
        studio.authoring.phase
    );
    Ok(())
}
