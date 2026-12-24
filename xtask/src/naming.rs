//! No path and no declared name of the sources carries an identifier of the
//! roadmap: a numbered phase, milestone or sprint, or the roadmap itself.

use crate::process::{Runner, failure};
use crate::sources;
use std::fs;
use std::io;
use std::path::Path;

/// Words that, before a number, say when something was built. Without one they
/// are ordinary words of games: the phase of an animation, a sprint.
const NUMBERED: [&str; 4] = ["phase", "fase", "milestone", "sprint"];
const ALWAYS: &str = "roadmap";

/// The words a Rust item or binding is declared with.
const DECLARING: [&str; 9] = [
    "const", "enum", "fn", "let", "mod", "static", "struct", "trait", "type",
];

/// The words of a name in lower case, split at marks, at capitals and between
/// letters and digits.
fn words(name: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut before: Option<char> = None;
    for held in name.chars() {
        if !held.is_alphanumeric() {
            before = None;
            continue;
        }
        let begins = before.is_none_or(|before| {
            before.is_ascii_digit() != held.is_ascii_digit()
                || (before.is_lowercase() && held.is_uppercase())
        });
        if begins {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut() {
            word.push(held.to_ascii_lowercase());
        }
        before = Some(held);
    }
    words
}

fn names_a_stage(name: &str) -> bool {
    let words = words(name);
    words.iter().any(|word| word == ALWAYS)
        || words.iter().zip(words.iter().skip(1)).any(|(word, next)| {
            NUMBERED.contains(&word.as_str()) && next.chars().all(|held| held.is_ascii_digit())
        })
}

/// The names a line of Rust declares.
fn declared(line: &str) -> Vec<&str> {
    let tokens: Vec<&str> = line
        .split(|held: char| !(held.is_alphanumeric() || held == '_'))
        .filter(|token| !token.is_empty() && *token != "mut")
        .collect();
    tokens
        .iter()
        .zip(tokens.iter().skip(1))
        .filter(|(word, _)| DECLARING.contains(word))
        .map(|(_, name)| *name)
        .collect()
}

fn is_rust(path: &str) -> bool {
    path.ends_with(".rs") || path.ends_with(".rs.tmpl")
}

/// Every path git does not ignore, and every name its Rust sources declare.
pub fn check(runner: &mut Runner) -> io::Result<()> {
    let mut found = Vec::new();
    for name in sources::listed(runner)? {
        if !Path::new(&name).is_file() {
            continue;
        }
        if names_a_stage(&name) {
            found.push(name.clone());
        }
        if !is_rust(&name) {
            continue;
        }
        let text = String::from_utf8_lossy(&fs::read(&name)?).into_owned();
        for (at, line) in text.lines().enumerate() {
            for held in declared(line) {
                if names_a_stage(held) {
                    let line = (at + 1).to_string();
                    found.push([&name, ":", &line, " ", held].concat());
                }
            }
        }
    }
    if !found.is_empty() {
        return Err(failure(
            ["names of the roadmap: ", &found.join(", ")].concat(),
        ));
    }
    runner.note("FRAMEWORKS_NAMING_PASS")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_stages_are_told_from_words_of_games() {
        for name in [
            "phase_11",
            "Phase9",
            "PHASE_2_GATE",
            "tests/fase-3/a.rs",
            "milestone4",
            "sprint_2",
            "roadmap_checks",
        ] {
            assert!(names_a_stage(name), "{name}");
        }
        for name in [
            "CuePhase",
            "phase",
            "sprint_speed",
            "phase_of_2",
            "phases",
            "vector2",
        ] {
            assert!(!names_a_stage(name), "{name}");
        }
    }

    #[test]
    fn a_line_tells_the_names_it_declares() {
        assert_eq!(declared("pub(crate) fn cost_once() {"), ["cost_once"]);
        assert_eq!(declared("let mut held = fase;"), ["held"]);
        assert!(declared("// see the graph").is_empty());
    }
}
