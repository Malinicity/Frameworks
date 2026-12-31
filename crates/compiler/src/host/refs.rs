//! What a dialogue names by number is checked against the tables of the game, and the events
//! that a game names by row alone are given their one key.

use super::{SEVERAL, Tables, count, field};

use crate::gather::GAME;
use crate::rows::{Rows, rows};
use crate::written::{Wrong, declares};
use visual::semantic::{
    Act, Beat, Check, Held, RowRef, Symbols, TreeScore, TreeState, TreeTask, TreeValue,
};

/// The key of each event the game names by row alone, made by the one function
/// that makes it, so that no row meets the key of a tag.
pub(super) fn local_events(held: &Tables<'_>) -> String {
    let Some(events) = held.events.as_ref() else {
        return String::new();
    };
    let mut out = String::new();
    for at in (0..events.rows.len()).filter(|at| field(events, *at, "Tag").is_ok_and(str::is_empty))
    {
        out.push_str(
            &[
                "const LOCAL_EVENT_",
                &count(at),
                ": Option<quest_core::EventKey> = quest_core::gas::Bridge::local_event(",
                &count(at),
                ");\n",
            ]
            .concat(),
        );
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// For each event row of a document that installs its game: whether the game names it by its
/// row alone. `None` when the document is a fragment, where a key is only a number.
pub(crate) fn local_rows(symbols: &Symbols) -> Option<Vec<bool>> {
    let held = super::tables(symbols).ok().flatten()?;
    // With no table of its game, a document whose numbers name no row is source only.
    if !declares(symbols, GAME) && (admit(symbols, &held).is_err() || admit_trees(symbols).is_err())
    {
        return None;
    }
    let events = held.events.as_ref()?;
    Some(
        (0..events.rows.len())
            .map(|at| field(events, at, "Tag").is_ok_and(str::is_empty))
            .collect(),
    )
}

fn size(held: &Option<Rows<'_>>) -> usize {
    held.as_ref().map_or(0, |held| held.rows.len())
}

/// Every number a dialogue uses stands for a row of the table it names: a tag, an ability, an
/// item, a quest or an attribute. Attributes count from one, the rest from zero. A row named
/// by name is checked where it is given its number.
pub(super) fn admit(symbols: &Symbols, held: &Tables<'_>) -> Result<(), Wrong> {
    let sizes = Sizes {
        tags: size(&held.tags),
        abilities: size(&held.abilities),
        items: size(&held.items),
        quests: size(&rows(symbols, "Quest", SEVERAL)?),
        attributes: size(&rows(symbols, "Attribute", SEVERAL)?),
    };
    for content in &symbols.contents {
        match &content.what {
            Held::Dialogue(dialogue) => {
                for (at, beat) in dialogue.beats.iter().enumerate() {
                    sizes
                        .beat(beat)
                        .map_err(|lack| Wrong::beat(lack.of_dialogue(), content.id, at))?;
                }
            }
            // Widgets use no numbers, and animations are refused by the analysis
            // as not built yet.
            Held::Table(_)
            | Held::Timeline(_)
            | Held::Query(_)
            | Held::StateTree(_)
            | Held::Widget(_)
            | Held::Animation(_) => {}
        }
    }
    Ok(())
}

/// The same of what the state trees ask and do, with the host or without it.
pub(crate) fn admit_trees(symbols: &Symbols) -> Result<(), Wrong> {
    let of = |name| rows(symbols, name, SEVERAL).map(|held| size(&held));
    let sizes = Sizes {
        tags: of("Tag")?,
        abilities: of("Ability")?,
        items: of("Item")?,
        quests: of("Quest")?,
        attributes: of("Attribute")?,
    };
    for content in &symbols.contents {
        let Some(tree) = content.state_tree() else {
            continue;
        };
        for (at, state) in tree.states.iter().enumerate() {
            sizes
                .state(state)
                .map_err(|lack| Wrong::state(lack.of_state(), content.id, at))?;
        }
        tree.variables
            .iter()
            .try_for_each(|held| sizes.read(&held.start))
            .map_err(|lack| Wrong::tree(lack.of_state(), content.id))?;
    }
    Ok(())
}

/// The kind of row a number of a dialogue or of a tree stands for, and finds none of.
#[derive(Clone, Copy)]
enum Lack {
    Tag,
    Ability,
    Item,
    Quest,
    Attribute,
}

impl Lack {
    const fn of_dialogue(self) -> &'static str {
        match self {
            Self::Tag => "A dialogue names a tag that is not in the table of tags.",
            Self::Ability => "A dialogue names an ability that is not in the table of abilities.",
            Self::Item => "A dialogue names an item that is not in the table of items.",
            Self::Quest => "A dialogue names a quest that is not in the table of quests.",
            Self::Attribute => {
                "A dialogue asks for an attribute that is not in the table of attributes. Attributes count from 1."
            }
        }
    }

    const fn of_state(self) -> &'static str {
        match self {
            Self::Tag => "A state names a tag that is not in the table of tags.",
            Self::Ability => "A state names an ability that is not in the table of abilities.",
            Self::Item => "A state names an item that is not in the table of items.",
            Self::Quest => "A state names a quest that is not in the table of quests.",
            Self::Attribute => {
                "A state asks for an attribute that is not in the table of attributes. Attributes count from 1."
            }
        }
    }
}

struct Sizes {
    tags: usize,
    abilities: usize,
    items: usize,
    quests: usize,
    attributes: usize,
}

/// A number below the number of rows of its table.
fn within(row: &RowRef, of: usize) -> bool {
    row.number()
        .is_none_or(|key| usize::try_from(key).is_ok_and(|key| key < of))
}

fn found(ok: bool, lack: Lack) -> Result<(), Lack> {
    if ok { Ok(()) } else { Err(lack) }
}

impl Sizes {
    fn state(&self, state: &TreeState) -> Result<(), Lack> {
        self.check(&state.asks)?;
        if let TreeScore::Attribute(row) = &state.score {
            self.attribute(row)?;
        }
        state.tasks.iter().try_for_each(|task| match task {
            TreeTask::Do(act) => self.act(act),
            TreeTask::Aim { ability, event, .. } => {
                found(within(ability, self.abilities), Lack::Ability)?;
                found(within(event, self.tags), Lack::Tag)
            }
            _ => Ok(()),
        })
    }

    /// Attributes count from one.
    fn attribute(&self, row: &RowRef) -> Result<(), Lack> {
        let counted = row.number() != Some(0) && within(row, self.attributes + 1);
        found(counted, Lack::Attribute)
    }

    /// The rows a variable read from the game names are there.
    fn read(&self, value: &TreeValue) -> Result<(), Lack> {
        match value {
            TreeValue::Attribute(row) => self.attribute(row),
            TreeValue::Ratio(of, over) => self.attribute(of).and_then(|()| self.attribute(over)),
            TreeValue::Items(row) => found(within(row, self.items), Lack::Item),
            TreeValue::Ready(row) => found(within(row, self.abilities), Lack::Ability),
            TreeValue::Flag(_)
            | TreeValue::Whole(_)
            | TreeValue::Number(_)
            | TreeValue::Place
            | TreeValue::Actor
            | TreeValue::Distance(_) => Ok(()),
        }
    }

    fn beat(&self, beat: &Beat) -> Result<(), Lack> {
        match beat {
            Beat::Do { act, .. } => self.act(act),
            Beat::Branch { checks, .. } => checks.iter().try_for_each(|check| self.check(check)),
            Beat::Offer { options } => options
                .iter()
                .flat_map(|offer| offer.shown.iter().chain(&offer.usable))
                .try_for_each(|check| self.check(check)),
            _ => Ok(()),
        }
    }

    fn act(&self, act: &Act) -> Result<(), Lack> {
        match act {
            Act::SendEvent(key) | Act::AddTag(key) | Act::RemoveTag(key) | Act::PlayCue(key) => {
                found(within(key, self.tags), Lack::Tag)
            }
            Act::ActivateAbility(key) => found(within(key, self.abilities), Lack::Ability),
            Act::GiveItem { key, .. } | Act::TakeItem { key, .. } => {
                found(within(key, self.items), Lack::Item)
            }
            Act::Trade { key, give, .. } => found(
                within(key, self.items) && within(give, self.items),
                Lack::Item,
            ),
            Act::StartQuest(key) => found(within(key, self.quests), Lack::Quest),
            Act::QuestEvent(_) | Act::Count(_) | Act::SetNumber { .. } | Act::AddNumber { .. } => {
                Ok(())
            }
        }
    }

    fn check(&self, check: &Check) -> Result<(), Lack> {
        match check {
            Check::Always | Check::Number { .. } => Ok(()),
            Check::Tag { key } => found(within(key, self.tags), Lack::Tag),
            Check::Item { key, .. } => found(within(key, self.items), Lack::Item),
            Check::Quest { key, .. } => found(within(key, self.quests), Lack::Quest),
            Check::Attribute { key, .. } => self.attribute(key),
        }
    }
}
