//! The tests that `cargo test` leaves ignored because they take the engine.
//! Verification runs them by name; ignored measurements stay out, and so do
//! the helpers that other tests start.

use crate::process::{Runner, failure};
use std::io;

struct Selection {
    name: &'static str,
    /// The package and the test target.
    target: &'static [&'static str],
    /// What the test harness is given after `--ignored`.
    filter: &'static [&'static str],
}

const SELECTIONS: [Selection; 5] = [
    Selection {
        name: "engine-catalog",
        target: &["-p", "builder", "--test", "native"],
        filter: &["catalog::", "--skip", "catalog::offered::"],
    },
    Selection {
        name: "engine-offered",
        target: &["-p", "builder", "--test", "native"],
        filter: &["catalog::offered::"],
    },
    Selection {
        name: "engine-cancel",
        target: &["-p", "editor", "--bin", "editor"],
        filter: &["api::tests::compile::"],
    },
    Selection {
        name: "engine-publish",
        target: &["-p", "editor", "--test", "api_compile"],
        filter: &[],
    },
    // It exports a game: the templates are `FRAMEWORKS_AOT_TEMPLATES`, or
    // else `target/templates`.
    Selection {
        name: "engine-examples",
        target: &["-p", "editor", "--test", "docs_examples"],
        filter: &[],
    },
];

/// How many tests the harness says passed.
fn passed(output: &str) -> usize {
    let mut total = 0;
    for line in output.lines() {
        let Some(counts) = line.trim().strip_prefix("test result: ok.") else {
            continue;
        };
        let mut words = counts.split_whitespace();
        let count = words.next().and_then(|word| word.parse::<usize>().ok());
        if words.next() == Some("passed;")
            && let Some(count) = count
        {
            total += count;
        }
    }
    total
}

fn ran(name: &str, output: &str) -> io::Result<usize> {
    match passed(output) {
        0 => Err(failure([name, ": the selection ran no test"].concat())),
        count => Ok(count),
    }
}

pub fn run(runner: &mut Runner) -> io::Result<()> {
    for selection in &SELECTIONS {
        let mut args = vec!["test", "--all-features"];
        args.extend(selection.target);
        args.extend(["--", "--ignored"]);
        args.extend(selection.filter);
        let output = runner.cargo(selection.name, &args)?;
        let count = ran(selection.name, &output)?.to_string();
        runner.note(&["FRAMEWORKS_ENGINE_TESTS_PASS ", selection.name, " ", &count].concat())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_that_runs_no_test_fails() {
        let empty = "running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored";
        assert!(ran("empty", empty).is_err());
        assert!(ran("silent", "").is_err());
        let two = "test result: ok. 2 passed; 0 failed\ntest result: ok. 1 passed; 0 failed";
        assert_eq!(ran("two", two).ok(), Some(3));
    }
}
