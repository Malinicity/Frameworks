//! Debug text commands and an overlay over the one world. Switches work in a
//! debug build only; a release build says so and changes nothing.

mod overlay;
pub mod pages;
#[cfg(test)]
mod tests;

pub use overlay::GasOverlay;

use crate::{AbilitySystemComponent, failure_tag, library, with_world};
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::observe::Observed;
use gas_core::world::{ActivationContext, Debug, World};
use godot::classes::{Os, SceneTree};
use godot::prelude::*;
use pages::{Page, Watched};

const PREFIX: &str = "gas.";
const IGNORE_COSTS: &str = "ignore_costs";
const IGNORE_COOLDOWNS: &str = "ignore_cooldowns";
const SEPARATOR: &str = " | ";

fn say(parts: &[&str]) -> String {
    parts.concat()
}

/// The commands a person can type, in the order they are listed.
pub fn commands() -> Vec<String> {
    let mut found: Vec<String> = [IGNORE_COSTS, IGNORE_COOLDOWNS, "list", "activate"]
        .iter()
        .map(|word| say(&[PREFIX, word]))
        .collect();
    found.extend(pages::ALL.iter().map(|page| say(&[PREFIX, page.command()])));
    found
}

fn collect(node: &Gd<Node>, into: &mut Vec<(String, Gd<AbilitySystemComponent>)>) {
    if let Ok(component) = node.clone().try_cast::<AbilitySystemComponent>() {
        let named = component
            .get_parent()
            .map_or_else(|| component.get_name(), |parent| parent.get_name());
        let named = named.to_string();
        if !into.iter().any(|(held, _)| *held == named) {
            into.push((named, component));
        }
    }
    for child in node.get_children().iter_shared() {
        collect(&child, into);
    }
}

/// Every ability system under the scene of `within`, by the name of its owner.
pub fn entities(within: &Gd<Node>) -> Vec<(String, Gd<AbilitySystemComponent>)> {
    let mut found = Vec::new();
    if !within.is_instance_valid() || !within.is_inside_tree() {
        return found;
    }
    let tree: Gd<SceneTree> = within.get_tree();
    collect(&tree.get_root().upcast::<Node>(), &mut found);
    found
}

fn names(known: &[(String, Gd<AbilitySystemComponent>)]) -> String {
    let all: Vec<&str> = known.iter().map(|(name, _)| name.as_str()).collect();
    all.join(SEPARATOR)
}

fn unknown(command: &str) -> String {
    let listed = commands().join(SEPARATOR);
    say(&["GAS_Core: no such command '", command, "'. Try: ", &listed])
}

fn switch(command: &str, rest: &[&str], set: fn(&mut Debug, bool)) -> String {
    let said = match rest.first() {
        Some(word) => *word,
        None => "",
    };
    if said != "on" && said != "off" {
        return say(&[
            "GAS_Core: '",
            command,
            "' takes on or off, not '",
            said,
            "'.",
        ]);
    }
    if !Os::singleton().is_debug_build() {
        return say(&[
            "GAS_Core: '",
            command,
            "' is a debug-build switch. This is a release build, so nothing was changed.",
        ]);
    }
    let on = said == "on";
    let changed = with_world(|world| {
        let mut debug = world.debug();
        set(&mut debug, on);
        world.set_debug(debug);
    });
    match changed {
        Ok(()) => say(&["GAS_Core: '", command, "' is now ", said, "."]),
        Err(_) => say(&["GAS_Core: '", command, "' needs a running world."]),
    }
}

/// Run one line, the way a console would. The answer is the text to show.
pub fn run(line: &str, within: &Gd<Node>) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some((command, rest)) = words.split_first() else {
        return unknown("");
    };
    let Some(short) = command.strip_prefix(PREFIX) else {
        return unknown(command);
    };
    match short {
        IGNORE_COSTS => switch(command, rest, |debug, on| debug.ignore_costs = on),
        IGNORE_COOLDOWNS => switch(command, rest, |debug, on| debug.ignore_cooldowns = on),
        "list" => list(within, rest),
        "activate" => activate(within, rest),
        other => match Page::parse(other) {
            Some(page) => page_of(page, within, rest, command),
            None => unknown(command),
        },
    }
}

fn find(within: &Gd<Node>, named: &str) -> Result<Gd<AbilitySystemComponent>, String> {
    let known = entities(within);
    if let Some((_, component)) = known.iter().find(|(name, _)| name == named) {
        return Ok(component.clone());
    }
    Err(say(&[
        "GAS_Core: nothing called '",
        named,
        "' has an ability system. Try ",
        &names(&known),
        ".",
    ]))
}

fn list(within: &Gd<Node>, rest: &[&str]) -> String {
    let known = entities(within);
    if known.is_empty() {
        return "GAS_Core: nothing in the scene has an ability system.".to_owned();
    }
    let Some(named) = rest.first() else {
        let all: Vec<&str> = known.iter().map(|(name, _)| name.as_str()).collect();
        return all.join("\n");
    };
    let component = match find(within, named) {
        Ok(component) => component,
        Err(said) => return said,
    };
    let lines = read(&component, |seen, _, _| {
        let mut lines = Vec::new();
        for ability in &seen.abilities {
            let name = if ability.definition.name.is_empty() {
                "unnamed"
            } else {
                &ability.definition.name
            };
            let state = if ability.is_running() {
                "running"
            } else {
                "ready"
            };
            lines.push(say(&[
                "#",
                &ability.handle.number().to_string(),
                " ",
                name,
                " (",
                state,
                ")",
            ]));
        }
        lines
    });
    match lines {
        Some(lines) if !lines.is_empty() => lines.join("\n"),
        _ => say(&["GAS_Core: ", named, " has no granted abilities."]),
    }
}

/// Work with what an entity shows now, outside any other work on the world.
pub fn read<R>(
    component: &Gd<AbilitySystemComponent>,
    work: impl FnOnce(&Observed, &World, EntityId) -> R,
) -> Option<R> {
    let entity = component.bind().entity()?;
    with_world(|world| {
        let seen = world.observe(entity)?;
        Some(work(&seen, world, entity))
    })
    .ok()
    .flatten()
}

/// The rows of a page for one entity; what was watched only matters to the
/// attributes.
pub fn rows_of(
    component: &Gd<AbilitySystemComponent>,
    page: Page,
    watched: &Watched,
) -> Vec<pages::Row> {
    let held = library();
    let rows = read(component, |seen, world, _| {
        page.rows(seen, world, held.as_deref(), watched)
    });
    let Some(rows) = rows else {
        return Vec::new();
    };
    rows
}

fn page_of(page: Page, within: &Gd<Node>, rest: &[&str], command: &str) -> String {
    let Some(named) = rest.first() else {
        return say(&["GAS_Core: '", command, "' needs the name of an entity."]);
    };
    let component = match find(within, named) {
        Ok(component) => component,
        Err(said) => return said,
    };
    let rows = rows_of(&component, page, &Watched::default());
    if rows.is_empty() {
        let title = page.title().to_lowercase();
        return say(&["GAS_Core: ", named, " has no ", &title, "."]);
    }
    let lines: Vec<String> = rows.iter().map(pages::Row::said).collect();
    lines.join("\n")
}

fn activate(within: &Gd<Node>, rest: &[&str]) -> String {
    let (Some(entity_name), Some(ability_name)) = (rest.first(), rest.get(1)) else {
        return say(&[
            "GAS_Core: '",
            PREFIX,
            "activate' needs an entity and an ability.",
        ]);
    };
    let component = match find(within, entity_name) {
        Ok(component) => component,
        Err(said) => return said,
    };
    let wanted = ability_name.to_lowercase();
    let by_number = ability_name.parse::<u64>().ok();
    let handle: Option<AbilityHandle> = read(&component, |seen, _, _| {
        let found = seen.abilities.iter().find(|ability| {
            ability.definition.name.to_lowercase() == wanted
                || by_number.is_some_and(|number| ability.handle.number() == number)
        });
        found.map(|ability| ability.handle)
    })
    .flatten();
    let Some(handle) = handle else {
        return say(&[
            "GAS_Core: '",
            entity_name,
            "' has no ability called '",
            ability_name,
            "'.",
        ]);
    };
    let result = with_world(|world| world.try_activate(handle, ActivationContext::default()));
    match result {
        Ok(Ok(_)) => say(&[
            "GAS_Core: ",
            entity_name,
            " activated '",
            ability_name,
            "'.",
        ]),
        Ok(Err(error)) => {
            let tag = failure_tag(error).to_string();
            say(&[
                "GAS_Core: ",
                entity_name,
                " refused '",
                ability_name,
                "' - ",
                &tag,
                ".",
            ])
        }
        Err(_) => say(&["GAS_Core: '", PREFIX, "activate' needs a running world."]),
    }
}
