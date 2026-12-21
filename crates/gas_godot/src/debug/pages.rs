//! The four pages a person reads about one entity, as rows of words.

use gas_core::library::Library;
use gas_core::observe::{Change, Observed};
use gas_core::world::World;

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
}

pub const ALL: [Page; 4] = [Page::Attributes, Page::Effects, Page::Abilities, Page::Tags];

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
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Attributes => "Attributes",
            Self::Effects => "Active effects",
            Self::Abilities => "Abilities",
            Self::Tags => "Tags",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        ALL.into_iter().find(|page| page.command() == word)
    }

    /// The page a word names, the attributes when it names none.
    pub fn parse_or_first(word: &str) -> Self {
        let Some(page) = Self::parse(word) else {
            return Self::Attributes;
        };
        page
    }

    pub fn rows(
        self,
        seen: &Observed,
        world: &World,
        library: Option<&Library>,
        changes: &[Change],
    ) -> Vec<Row> {
        match self {
            Self::Attributes => attributes(seen, library, changes),
            Self::Effects => effects(seen, library),
            Self::Abilities => abilities(seen),
            Self::Tags => tags(seen, world),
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

fn abilities(seen: &Observed) -> Vec<Row> {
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
        let cells = vec![
            ability.definition.name.clone(),
            number(ability.level),
            state,
            waiting,
        ];
        drawn.push(row(cells, cooldown.active));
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
