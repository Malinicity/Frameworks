//! `run_tests`: build the project as `build` does, then run the unit tests of its handwritten
//! Rust modules in the crate that was built, as the Test Runner of an engine does.

use super::access::Workspace;
use super::compile::{Compiled, built, profile};
use super::contract::{Code, Refusal, Verb, number, text};
use super::making::{admitted, stopped};
use super::params::Params;
use super::project::going_on;
use builder::{Json, Store};

/// What every test of a handwritten module has in its name.
const MODULES: &str = "modules::";
/// The most of what Cargo said that is answered.
const LINES: usize = 80;

#[derive(Debug, Default, Eq, PartialEq)]
struct Summary {
    passed: u64,
    failed: u64,
    ignored: u64,
    failures: Vec<String>,
    /// Whether a test harness said how it ended: without it nothing ran.
    ran: bool,
}

fn counted(line: &str, what: &str) -> u64 {
    let before: String = line.split(what).take(1).collect();
    let last = before.split_whitespace().next_back();
    match last.map(str::parse) {
        Some(Ok(count)) => count,
        _ => 0,
    }
}

fn summed(said: &str) -> Summary {
    let mut summary = Summary::default();
    for line in said.lines() {
        if line.starts_with("test result:") {
            summary.ran = true;
            summary.passed += counted(line, " passed");
            summary.failed += counted(line, " failed");
            summary.ignored += counted(line, " ignored");
        } else if let Some(name) = line
            .strip_prefix("test ")
            .and_then(|held| held.strip_suffix(" ... FAILED"))
        {
            summary.failures.push(name.to_owned());
        }
    }
    summary
}

/// What the test harness is asked to match, anywhere in the name of a test. The crate that was
/// built holds the tests of the handwritten modules and no other.
fn selection(filter: Option<String>) -> String {
    match filter {
        Some(held) => held,
        None => MODULES.to_owned(),
    }
}

/// Refuses a run that selected no test: it proves nothing.
fn selected(summary: &Summary, filter: &str) -> Result<(), Refusal> {
    if summary.ran && summary.passed + summary.failed + summary.ignored == 0 {
        let why = ["No test of the handwritten modules matches ", filter].concat();
        return Err(Refusal::new(Code::NotFound, why));
    }
    Ok(())
}

pub(super) fn run(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let profile = profile(&mut params)?;
    let filter = params.optional_text("filter")?;
    params.end()?;
    let making = admitted(workspace, profile)?;
    going_on(workspace)?;
    let done = built(workspace, &making)?;
    let generated = done.generated.clone();
    let Some(generated) = generated.filter(|_| done.artifact != Json::Null) else {
        return Ok(done.answer(Verb::RunTests, false));
    };
    let filter = selection(filter);
    let cancel = &workspace.toolchain().cancel;
    let tested = Store::open(&making.state.join("build"))
        .map(|store| {
            let store = store.with_engine(making.engine.clone());
            store.with_project(&making.project)
        })
        .and_then(|store| store.test_modules(&generated, profile, &filter, cancel));
    let (succeeded, said) = tested.map_err(|why| {
        if cancel.load(std::sync::atomic::Ordering::Acquire) {
            stopped(workspace, &making, why.to_string())
        } else {
            Refusal::new(Code::WriteFailed, why.to_string())
        }
    })?;
    going_on(workspace)?;
    let summary = summed(&said);
    selected(&summary, &filter)?;
    let lines: Vec<_> = said.lines().collect();
    let tail = lines.get(lines.len().saturating_sub(LINES)..);
    let failures = summary.failures.iter().take(workspace.limits().items);
    let result = Vec::from([
        ("passed", number(summary.passed)),
        ("failed", number(summary.failed)),
        ("ignored", number(summary.ignored)),
        ("ran", Json::Bool(summary.ran)),
        (
            "failures",
            Json::List(failures.map(|name| text(name)).collect()),
        ),
        (
            "output",
            text(&tail.map_or(&[][..], |held| held).join("\n")),
        ),
    ]);
    Ok(Compiled::of(Verb::RunTests, !succeeded, result))
}

#[cfg(test)]
mod tests {
    use super::{Code, Summary, selected, selection, summed};

    #[test]
    fn a_test_name_is_matched_anywhere_in_a_module_test() {
        let asked = selection(Some(String::from("a_name")));
        assert!("modules::file::tests::a_name".contains(&asked), "{asked}");
        assert_eq!(selection(None), "modules::");
    }

    #[test]
    fn a_run_that_selects_no_test_is_refused() {
        let empty = summed("test result: ok. 0 passed; 0 failed; 0 ignored; 3 filtered out\n");
        let refused = selected(&empty, "a_name").map_err(|why| why.code);
        assert_eq!(refused, Err(Code::NotFound));
        let one = summed("test result: ok. 1 passed; 0 failed; 0 ignored; 0 filtered out\n");
        assert!(selected(&one, "a_name").is_ok());
        // A crate that did not compile is told by what Cargo said.
        assert!(selected(&summed("error[E0425]"), "a_name").is_ok());
    }

    #[test]
    fn what_cargo_says_of_the_tests_is_counted() {
        let said = "   Compiling game\ntest modules::a::tests::one ... ok\ntest modules::a::tests::two ... FAILED\ntest result: FAILED. 1 passed; 1 failed; 2 ignored; 0 measured; 0 filtered out\n";
        let wanted = Summary {
            passed: 1,
            failed: 1,
            ignored: 2,
            failures: Vec::from([String::from("modules::a::tests::two")]),
            ran: true,
        };
        assert_eq!(summed(said), wanted);
        assert!(!summed("error[E0425]: cannot find value").ran);
    }
}
