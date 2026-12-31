//! Running the unit tests of the crate a build wrote, as `cargo test` does: those of the
//! handwritten modules of the project among them.

use super::layout::freshen;
use super::{Profile, Store, StoreError};
use crate::environment::{BuildEnvironment, TARGET};
use crate::run::capture;
use compiler::Generated;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Long enough for a first compilation of the tests of a large game.
const PATIENCE: Duration = Duration::from_secs(30 * 60);

/// What Cargo is asked to do, in the profile that was built.
fn arguments(profile: Profile, filter: &str) -> Vec<&str> {
    let release = (profile == Profile::Release).then_some("--release");
    ["test", "--locked", "--offline", "--lib", "--target", TARGET]
        .into_iter()
        .chain(release)
        .chain(["--", filter])
        .collect()
}

impl Store {
    /// Run the tests whose names hold `filter` in the crate of `generated`, as a build of
    /// `profile` writes it for this project. Another project may have been built since its
    /// own: the crate is written again and tested under one lock. Says whether Cargo ended
    /// well, and what it and the tests said.
    pub fn test_modules(
        &self,
        generated: &Generated,
        profile: Profile,
        filter: &str,
        cancel: &AtomicBool,
    ) -> Result<(bool, String), StoreError> {
        let laid = self.lay(generated, profile, cancel)?;
        let directory = &laid.directory;
        let environment =
            BuildEnvironment::capture(directory, &self.root, self.engine.as_deref(), cancel)?;
        // Cargo tells what it has built by age alone, and built another crate here maybe.
        freshen(directory, &laid.generated)?;
        let arguments = arguments(profile, filter);
        let target = self.root.join("target").join("tests");
        let command = environment.command(&target, profile, &arguments);
        match capture(command, cancel, PATIENCE) {
            Ok(answer) => Ok((answer.success, [answer.stderr, answer.stdout].join("\n"))),
            Err(failure) => Err(StoreError::Cargo(failure)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Profile, arguments};

    #[test]
    fn a_release_run_tests_the_release_profile() {
        let asked = arguments(Profile::Release, "modules::");
        let harness = asked.iter().position(|held| *held == "--");
        let release = asked.iter().position(|held| *held == "--release");
        assert!(release.is_some() && release < harness, "{asked:?}");
        assert!(!arguments(Profile::Debug, "modules::").contains(&"--release"));
    }
}
