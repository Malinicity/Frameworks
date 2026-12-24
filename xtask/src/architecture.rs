//! What each crate of the workspace may depend on, read from `cargo metadata`,
//! and the crates that forbid unsafe code. Cargo itself refuses a cycle of
//! production dependencies.

use crate::json::Json;
use crate::process::{Runner, failure};
use std::env;
use std::fs;
use std::io;
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Role {
    /// Semantics and pure use cases: no engine.
    Domain,
    /// The compiler and the desktop application: no engine linked.
    Tool,
    /// What converts between the domain and the engine.
    Adapter,
    /// A game.
    Consumer,
    /// Verification alone.
    Check,
}

/// Every member of the workspace. A new one is classified here or refused.
const ROLES: [(&str, Role); 18] = [
    ("gas_core", Role::Domain),
    ("snapshot", Role::Domain),
    ("inventory_core", Role::Domain),
    ("quest_core", Role::Domain),
    ("dialogue_core", Role::Domain),
    ("states_core", Role::Domain),
    ("visual", Role::Tool),
    ("compiler", Role::Tool),
    ("builder", Role::Tool),
    ("debugger", Role::Tool),
    ("editor", Role::Tool),
    ("godot_adapter", Role::Adapter),
    ("gas_godot", Role::Adapter),
    ("rpg_godot", Role::Adapter),
    ("states_godot", Role::Adapter),
    ("action_sample", Role::Consumer),
    ("fixtures", Role::Check),
    ("xtask", Role::Check),
];

/// The crate whose one module of operating system calls allows unsafe code.
const SYSTEM_BOUNDARY: &str = "debugger";

fn role(name: &str) -> Option<Role> {
    ROLES
        .iter()
        .find(|(member, _)| *member == name)
        .map(|(_, role)| *role)
}

/// Why `from` may not depend on `on`, if it may not. `on` is a member of the
/// workspace or a third-party package; `production` is false for a
/// dev-dependency.
fn refusal(from: Role, on: &str, production: bool) -> Option<&'static str> {
    let engine_free = matches!(from, Role::Domain | Role::Tool);
    if engine_free && (on == "godot" || on.starts_with("godot-")) {
        return Some("does not link the engine");
    }
    let to = role(on)?;
    // The test consumers link the engine as adapters and games do.
    if engine_free && (matches!(to, Role::Adapter | Role::Consumer) || on == "fixtures") {
        return Some("does not link the engine");
    }
    if !production {
        return None;
    }
    match from {
        Role::Domain if to != Role::Domain => Some("depends on domain crates alone"),
        Role::Tool if to != Role::Tool => Some("depends on tooling alone"),
        Role::Adapter | Role::Consumer if !matches!(to, Role::Domain | Role::Adapter) => {
            Some("ships in a game, which has no tooling")
        }
        _ => None,
    }
}

fn metadata() -> io::Result<Json> {
    let cargo = env::var_os("CARGO");
    let mut command = match &cargo {
        Some(path) => Command::new(path),
        None => Command::new("cargo"),
    };
    let output = command
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1"])
        .output()?;
    if !output.status.success() {
        return Err(failure(
            [
                "cargo metadata failed: ",
                &String::from_utf8_lossy(&output.stderr),
            ]
            .concat(),
        ));
    }
    Json::parse(&String::from_utf8_lossy(&output.stdout))
}

fn field<'a>(held: &'a Json, key: &str) -> io::Result<&'a str> {
    held.get(key)
        .and_then(Json::text)
        .ok_or_else(|| failure(["cargo metadata lacks ", key].concat()))
}

/// Whether the root of a library or of a program is one of the unit's own.
fn is_production_target(target: &Json) -> bool {
    target.get("kind").is_some_and(|kinds| {
        kinds.items().iter().any(|kind| {
            kind.text()
                .is_some_and(|kind| matches!(kind, "bin" | "lib" | "rlib" | "cdylib"))
        })
    })
}

fn unsafe_attribute(name: &str) -> &'static str {
    if name == SYSTEM_BOUNDARY {
        "#![deny(unsafe_code)]"
    } else {
        "#![forbid(unsafe_code)]"
    }
}

/// Everything wrong with one package.
fn package(held: &Json, found: &mut Vec<String>) -> io::Result<()> {
    let name = field(held, "name")?;
    let Some(from) = role(name) else {
        found.push([name, " is not classified in xtask/src/architecture.rs"].concat());
        return Ok(());
    };
    let dependencies = held
        .get("dependencies")
        .ok_or_else(|| failure("cargo metadata lacks dependencies"))?;
    for dependency in dependencies.items() {
        let on = field(dependency, "name")?;
        let production = dependency.get("kind").and_then(Json::text) != Some("dev");
        if let Some(why) = refusal(from, on, production) {
            found.push([name, " -> ", on, ": ", name, " ", why].concat());
        }
    }
    if !matches!(from, Role::Domain | Role::Tool) {
        return Ok(());
    }
    let targets = held
        .get("targets")
        .ok_or_else(|| failure("cargo metadata lacks targets"))?;
    let attribute = unsafe_attribute(name);
    for target in targets.items() {
        if !is_production_target(target) {
            continue;
        }
        let root = field(target, "src_path")?;
        let text = fs::read_to_string(root)?;
        if !text.lines().any(|line| line.trim() == attribute) {
            found.push([root, " lacks ", attribute].concat());
        }
    }
    Ok(())
}

pub fn check(runner: &mut Runner) -> io::Result<()> {
    let metadata = metadata()?;
    let packages = metadata
        .get("packages")
        .map(Json::items)
        .filter(|packages| !packages.is_empty())
        .ok_or_else(|| failure("cargo metadata names no package"))?;
    let mut found = Vec::new();
    for held in packages {
        package(held, &mut found)?;
    }
    if !found.is_empty() {
        return Err(failure(["architecture: ", &found.join("; ")].concat()));
    }
    let count = packages.len().to_string();
    runner.note(&["FRAMEWORKS_ARCHITECTURE_PASS ", &count, " crates"].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_domain_and_the_tools_never_reach_the_engine() {
        for from in [Role::Domain, Role::Tool] {
            for on in ["godot", "godot-ffi", "gas_godot", "action_sample"] {
                for production in [true, false] {
                    assert!(refusal(from, on, production).is_some(), "{from:?} {on}");
                }
            }
        }
        assert!(refusal(Role::Adapter, "godot", true).is_none());
    }

    #[test]
    fn production_edges_follow_the_layers() {
        assert!(refusal(Role::Domain, "compiler", true).is_some());
        assert!(refusal(Role::Tool, "gas_core", true).is_some());
        assert!(refusal(Role::Adapter, "builder", true).is_some());
        assert!(refusal(Role::Consumer, "editor", true).is_some());
        assert!(refusal(Role::Adapter, "builder", false).is_none());
        assert!(refusal(Role::Domain, "snapshot", true).is_none());
        assert!(refusal(Role::Tool, "sha2", true).is_none());
    }
}
