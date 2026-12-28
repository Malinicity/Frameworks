//! The World Capacity of Project Settings: what is typed for each capacity of
//! the world of the game, and what of it is written to `project.godot`. An empty
//! one is left to the core.

use builder::{WORLD_LIMITS_SECTION, setting, world_limit_key, world_limit_value};
use compiler::{WorldLimit, WorldLimits};
use std::collections::BTreeMap;

/// The text written for each capacity, as read or as typed.
pub type Texts = BTreeMap<WorldLimit, String>;

/// What the text of `project.godot` says for each capacity it names, even when
/// that is not a capacity, so that it can be seen and put right.
pub(super) fn texts(settings: &str) -> Texts {
    let held = WorldLimit::ALL.into_iter().filter_map(|limit| {
        let value = setting(settings, WORLD_LIMITS_SECTION, &world_limit_key(limit))?;
        Some((limit, value.to_owned()))
    });
    held.collect()
}

pub(super) fn typed(texts: &Texts, limit: WorldLimit) -> &str {
    texts.get(&limit).map_or("", |held| held.trim())
}

/// The capacities `texts` asks for, or what is wrong with the first that is not
/// one.
fn asked(texts: &Texts) -> Result<WorldLimits, String> {
    let mut limits = WorldLimits::default();
    for limit in WorldLimit::ALL {
        let text = typed(texts, limit);
        if text.is_empty() {
            continue;
        }
        if !limits.set(limit, world_limit_value(limit, text)?) {
            return Err(["gas/limits/", limit.name(), " is out of its range"].concat());
        }
    }
    Ok(limits)
}

/// What the dialog says under the capacities.
pub(super) fn summary(texts: &Texts) -> String {
    match asked(texts) {
        Ok(limits) => {
            let mebibytes = builder::world_memory(&limits).div_ceil(1 << 20);
            [
                "About ",
                &mebibytes.to_string(),
                " MiB of memory once all ",
                &limits.of(WorldLimit::Entities).to_string(),
                " entities exist. Every item bag, chests and shops too, takes an entity.",
            ]
            .concat()
        }
        Err(why) => why,
    }
}

/// The capacities `now` changes from `held`; one that is not a capacity is
/// refused. What was not touched is not written again.
pub(super) fn changes(held: &Texts, now: &Texts) -> Result<Vec<(WorldLimit, Option<u32>)>, String> {
    let mut changes = Vec::new();
    for limit in WorldLimit::ALL {
        let text = typed(now, limit);
        if text == typed(held, limit) {
            continue;
        }
        let value = if text.is_empty() {
            None
        } else {
            Some(world_limit_value(limit, text)?)
        };
        changes.push((limit, value));
    }
    Ok(changes)
}
