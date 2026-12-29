//! The room of the world of the game, which a project chooses in the
//! `[frameworks]` section of its settings as `gas/limits/<name>`.

use super::settings::{key_of, read};
use super::text::Text;
use super::write::{Setting, write_settings};
use compiler::{Generated, WorldLimit, WorldLimits};
use std::borrow::Cow;
use std::io;
use std::path::Path;

/// The section of `project.godot` the capacities are written in.
pub const WORLD_LIMITS_SECTION: &str = "frameworks";
const PREFIX: &str = "gas/limits/";

fn wrong(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

/// The key of `limit` in its section.
pub fn world_limit_key(limit: WorldLimit) -> String {
    [PREFIX, limit.name()].concat()
}

/// The capacity `text` states for `limit`, or why it is not one.
pub fn world_limit_value(limit: WorldLimit, text: &str) -> Result<u32, String> {
    let number = text.parse::<u32>().ok();
    let fits = number.filter(|held| (1..=limit.ceiling()).contains(held));
    fits.ok_or_else(|| {
        [
            "gas/limits/",
            limit.name(),
            " must be a whole number from 1 to ",
            &limit.ceiling().to_string(),
        ]
        .concat()
    })
}

fn chosen(text: &Text) -> io::Result<WorldLimits> {
    let mut limits = WorldLimits::default();
    let sections = text
        .sections
        .iter()
        .filter(|held| text.tag(held) == WORLD_LIMITS_SECTION);
    // The last of two entries of one key is what the engine takes.
    for entry in sections.flat_map(|held| &held.entries) {
        let key = key_of(text, entry);
        let Some(name) = key.strip_prefix(PREFIX) else {
            continue;
        };
        let Some(limit) = WorldLimit::named(name) else {
            let why = [&key, " is not a capacity of the world"].concat();
            return Err(wrong(why));
        };
        let value = world_limit_value(limit, text.at(&entry.value)).map_err(wrong)?;
        if !limits.set(limit, value) {
            return Err(wrong([&key, " is out of its range"].concat()));
        }
    }
    Ok(limits)
}

/// The capacities the text of `project.godot` chooses. A value that is not one,
/// and a name that is not a capacity, are refused.
pub fn world_limits(settings: &str) -> io::Result<WorldLimits> {
    let text = Text::read(settings.to_owned())
        .map_err(|broken| wrong(["line ", &broken.0.to_string(), " cannot be read"].concat()))?;
    chosen(&text)
}

/// `settings` with each of `changes` written, or left to the core when `None`.
/// What is not asked for stays byte for byte.
pub fn with_world_limits(
    settings: &str,
    changes: &[(WorldLimit, Option<u32>)],
) -> io::Result<String> {
    let mut held = Vec::new();
    for &(limit, value) in changes {
        if let Some(value) = value {
            world_limit_value(limit, &value.to_string())
                .map_err(|why| io::Error::new(io::ErrorKind::InvalidInput, why))?;
        }
        held.push((world_limit_key(limit), value.map(|held| held.to_string())));
    }
    let asked: Vec<Setting<'_>> = held
        .iter()
        .map(|(key, value)| Setting {
            section: WORLD_LIMITS_SECTION,
            key,
            value: value.as_deref(),
        })
        .collect();
    write_settings(settings, &asked)
}

/// About how many bytes the world takes once every entity it has room for
/// exists.
pub fn world_memory(limits: &WorldLimits) -> u64 {
    let reserved = WorldLimit::ALL
        .into_iter()
        .map(|limit| u64::from(limits.of(limit)) * limit.unit_bytes());
    let entity = WorldLimit::ENTITY_BYTES + reserved.sum::<u64>();
    u64::from(limits.of(WorldLimit::Entities)).saturating_mul(entity)
}

/// `generated` with the room the settings of `project` ask for.
pub(crate) fn limited<'a>(
    project: Option<&Path>,
    generated: &'a Generated,
) -> io::Result<Cow<'a, Generated>> {
    let held = Cow::Borrowed(generated);
    let Some(project) = project.filter(|_| generated.has_world()) else {
        return Ok(held);
    };
    let said = |error: io::Error| wrong(["project.godot: ", &error.to_string()].concat());
    let Some(text) = read(&project.join("project.godot")).map_err(said)? else {
        return Ok(held);
    };
    let limits = chosen(&text).map_err(said)?;
    if limits.is_empty() {
        return Ok(held);
    }
    let mut made = generated.clone();
    made.limit_world(&limits);
    Ok(Cow::Owned(made))
}
