//! The pages a person reads about one entity, as rows of words.

use gas_core::library::Library;
use gas_core::observe::{Change, Observed};
use gas_core::world::{ActivationError, ActivationResult, World};

/// What was heard of the entity since it was first watched.
#[derive(Default)]
pub struct Watched<'a> {
    pub changes: &'a [Change],
}

pub struct Row {
    pub cells: Vec<String>,
    /// Worth the eye: something is off, waiting or refused.
    pub notable: bool,
}

impl Row {
    pub fn said(&self) -> String {
        self.cells.join(" | ")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Attributes,
    Effects,
    Abilities,
    Tags,
    Scopes,
}

pub const ALL: [Page; 5] = [
    Page::Attributes,
    Page::Effects,
    Page::Abilities,
    Page::Tags,
    Page::Scopes,
];

pub fn number(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if (rounded - rounded.round()).abs() < f64::EPSILON {
        return (rounded.round() as i64).to_string();
    }
    rounded.to_string()
}

fn seconds(value: f64) -> String {
    if value <= 0.0 {
        return "-".to_owned();
    }
    [number(value).as_str(), "s"].concat()
}

fn turns(value: u32) -> String {
    if value == 0 {
        return "-".to_owned();
    }
    value.to_string()
}

fn row(cells: Vec<String>, notable: bool) -> Row {
    Row { cells, notable }
}

impl Page {
    pub fn command(self) -> &'static str {
        match self {
            Self::Attributes => "attributes",
            Self::Effects => "effects",
            Self::Abilities => "abilities",
            Self::Tags => "tags",
            Self::Scopes => "scopes",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Attributes => "Attributes",
            Self::Effects => "Active effects",
            Self::Abilities => "Abilities",
            Self::Tags => "Tags",
            Self::Scopes => "Activation scopes",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        ALL.into_iter().find(|page| page.command() == word)
    }

    /// What to say of a word that names no page.
    pub fn unknown(word: &str) -> String {
        let pages = ALL.map(Page::command).join(", ");
        [
            "GAS_Core: no page is named '",
            word,
            "'; the pages are ",
            &pages,
            ".",
        ]
        .concat()
    }

    pub fn rows(
        self,
        seen: &Observed,
        world: &World,
        library: Option<&Library>,
        watched: &Watched,
    ) -> Vec<Row> {
        match self {
            Self::Attributes => attributes(seen, library, watched.changes),
            Self::Effects => effects(seen, library),
            Self::Abilities => abilities(seen, world),
            Self::Tags => tags(seen, world),
            Self::Scopes => scopes(seen, world),
        }
    }
}

fn attribute_name(library: Option<&Library>, id: gas_core::identity::AttributeId) -> String {
    let Some(library) = library else {
        return id.value().to_string();
    };
    let mut named = library.catalog().attributes();
    let found = named.find(|(_, held)| *held == id);
    found.map_or_else(|| id.value().to_string(), |(name, _)| name.to_string())
}

fn attributes(seen: &Observed, library: Option<&Library>, changes: &[Change]) -> Vec<Row> {
    let mut drawn = Vec::with_capacity(seen.attributes.len());
    for attribute in &seen.attributes {
        let last = changes
            .iter()
            .find(|change| change.attribute == attribute.id);
        let last = last.map_or_else(
            || "-".to_owned(),
            |change| {
                let sign = if change.delta() >= 0.0 { "+" } else { "" };
                [sign, number(change.delta()).as_str()].concat()
            },
        );
        let cells = vec![
            attribute_name(library, attribute.id),
            number(attribute.base),
            number(attribute.current),
            last,
        ];
        let notable = (attribute.base - attribute.current).abs() > 1e-9;
        drawn.push(row(cells, notable));
    }
    drawn
}

fn effects(seen: &Observed, library: Option<&Library>) -> Vec<Row> {
    let mut drawn = Vec::with_capacity(seen.effects.len());
    for effect in &seen.effects {
        let name = library.and_then(|library| library.effect_name(&effect.definition));
        let cells = vec![
            name.map_or_else(String::new, str::to_owned),
            effect.stacks.to_string(),
            seconds(effect.seconds_left),
            turns(effect.turns_left),
            if effect.inhibited {
                "not in force"
            } else {
                "in force"
            }
            .to_owned(),
        ];
        drawn.push(row(cells, effect.inhibited));
    }
    drawn
}

/// The words of the original's receipt statuses.
pub(crate) fn answered(result: ActivationResult) -> &'static str {
    let Err(error) = result else {
        return "SUCCESS";
    };
    match error {
        ActivationError::AlreadyActive => "ALREADY_ACTIVE",
        ActivationError::OnCooldown => "ON_COOLDOWN",
        ActivationError::BlockedTag => "BLOCKED_BY_TAGS",
        ActivationError::MissingTag => "MISSING_REQUIRED_TAGS",
        ActivationError::InsufficientResources => "INSUFFICIENT_RESOURCES",
        ActivationError::InternalError => "ACTIVATION_FAILED",
        ActivationError::PendingRemoval => "PENDING_REMOVAL",
        ActivationError::BlockedByActiveAbility => "BLOCKED_BY_ACTIVE_ABILITY",
        ActivationError::BlockedExternally => "BLOCKED_EXTERNALLY",
        ActivationError::CapacityExceeded => "CAPACITY_EXCEEDED",
        ActivationError::NotFound => "SPEC_NOT_FOUND",
        ActivationError::MissingTarget => "MISSING_TARGET",
    }
}

/// One row for each run that has not ended.
fn scopes(seen: &Observed, world: &World) -> Vec<Row> {
    let mut drawn = Vec::new();
    for ability in &seen.abilities {
        for scope in world.activation_scopes(ability.handle) {
            let paid = if scope.committed {
                "committed"
            } else {
                "not committed"
            };
            let cells = vec![
                ability.definition.name.clone(),
                ["run ", scope.activation.value().to_string().as_str()].concat(),
                paid.to_owned(),
                [scope.tasks.to_string().as_str(), " waiting"].concat(),
            ];
            drawn.push(row(cells, false));
        }
    }
    drawn
}

fn abilities(seen: &Observed, world: &World) -> Vec<Row> {
    let mut drawn = Vec::with_capacity(seen.abilities.len());
    for ability in &seen.abilities {
        let state = if ability.is_running() {
            ["running x", ability.active.to_string().as_str()].concat()
        } else {
            "ready".to_owned()
        };
        let cooldown = &ability.cooldown;
        let waiting = if !cooldown.active {
            "ready".to_owned()
        } else if cooldown.infinite {
            "until removed".to_owned()
        } else {
            let mut said = Vec::new();
            if cooldown.seconds_remaining > 0.0 {
                said.push(seconds(cooldown.seconds_remaining));
            }
            if cooldown.turns_remaining > 0 {
                said.push([turns(cooldown.turns_remaining).as_str(), " turns"].concat());
            }
            if said.is_empty() {
                "on cooldown".to_owned()
            } else {
                said.join(", ")
            }
        };
        let last = world.last_activation(ability.handle);
        let refused = last.is_some_and(|result| result.is_err());
        let cells = vec![
            ability.definition.name.clone(),
            number(ability.level),
            state,
            waiting,
            last.map_or("-", answered).to_owned(),
        ];
        drawn.push(row(cells, cooldown.active || refused));
    }
    drawn
}

fn tags(seen: &Observed, world: &World) -> Vec<Row> {
    let mut drawn = Vec::with_capacity(seen.tags.len());
    for tag in &seen.tags {
        let name = world
            .table()
            .name(tag.tag)
            .map_or_else(String::new, str::to_owned);
        let family_only = tag.is_a_family_only();
        let cells = vec![
            name,
            tag.count.to_string(),
            tag.family_count.to_string(),
            if family_only {
                "through children"
            } else {
                "held"
            }
            .to_owned(),
        ];
        drawn.push(row(cells, family_only));
    }
    drawn
}
