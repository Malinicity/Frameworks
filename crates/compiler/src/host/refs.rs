//! What a dialogue names by number is checked against the tables of the game, and the events
//! that a game names by row alone are given their one key.

use super::{SEVERAL, Tables, count, field, names};

use crate::rows::{Rows, rows};
use crate::written::Wrong;
use visual::semantic::{Act, Beat, Check, Held, StateTree, Symbols, TreeTask};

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
    if names(&rows(symbols, "Quest", SEVERAL).ok().flatten()).is_empty() {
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
/// item, a quest or an attribute. Attributes count from one, the rest from zero.
pub(super) fn admit(symbols: &Symbols, held: &Tables<'_>) -> Result<(), Wrong> {
    let attributes = rows(symbols, "Attribute", SEVERAL)?;
    let sizes = Sizes {
        tags: size(&held.tags),
        abilities: size(&held.abilities),
        items: held.items.rows.len(),
        quests: size(&rows(symbols, "Quest", SEVERAL)?),
        attributes: size(&attributes),
    };
    for content in &symbols.contents {
        match &content.what {
            Held::Dialogue(dialogue) => {
                for (at, beat) in dialogue.beats.iter().enumerate() {
                    sizes
                        .beat(beat)
                        .map_err(|why| Wrong::beat(why, content.id, at))?;
                }
            }
            Held::StateTree(tree) => sizes.tree(tree).map_err(|_| STATE_LACKS)?,
            Held::Table(_) | Held::Timeline(_) => {}
        }
    }
    Ok(())
}

struct Sizes {
    tags: usize,
    abilities: usize,
    items: usize,
    quests: usize,
    attributes: usize,
}

fn within(key: u32, of: usize) -> bool {
    usize::try_from(key).is_ok_and(|key| key < of)
}

const STATE_LACKS: &str = "A state names something that is not in the tables of the game.";

impl Sizes {
    fn tree(&self, tree: &StateTree) -> Result<(), &'static str> {
        for state in &tree.states {
            self.check(state.asks)?;
            for task in &state.tasks {
                if let TreeTask::Do(act) = task {
                    self.act(*act)?;
                }
            }
        }
        Ok(())
    }

    fn beat(&self, beat: &Beat) -> Result<(), &'static str> {
        match beat {
            Beat::Do { act, .. } => self.act(*act),
            Beat::Offer { options } => options
                .iter()
                .flat_map(|offer| [offer.shown, offer.usable])
                .try_for_each(|check| self.check(check)),
            _ => Ok(()),
        }
    }

    fn act(&self, act: Act) -> Result<(), &'static str> {
        let (ok, lacks) = match act {
            Act::SendEvent(key) | Act::AddTag(key) | Act::RemoveTag(key) | Act::PlayCue(key) => (
                within(key, self.tags),
                "A dialogue names a tag that is not in the table of tags.",
            ),
            Act::ActivateAbility(key) => (
                within(key, self.abilities),
                "A dialogue names an ability that is not in the table of abilities.",
            ),
            Act::GiveItem { key, .. } | Act::TakeItem { key, .. } => (
                within(key, self.items),
                "A dialogue names an item that is not in the table of items.",
            ),
            Act::Trade { key, give, .. } => (
                within(key, self.items) && within(give, self.items),
                "A dialogue names an item that is not in the table of items.",
            ),
            Act::StartQuest(key) => (
                within(key, self.quests),
                "A dialogue names a quest that is not in the table of quests.",
            ),
            Act::QuestEvent(_) | Act::Count(_) => (true, ""),
        };
        if ok { Ok(()) } else { Err(lacks) }
    }

    fn check(&self, check: Check) -> Result<(), &'static str> {
        let (ok, lacks) = match check {
            Check::Always => (true, ""),
            Check::Item { key, .. } => (
                within(key, self.items),
                "A dialogue asks for an item that is not in the table of items.",
            ),
            Check::Quest { key, .. } => (
                within(key, self.quests),
                "A dialogue asks about a quest that is not in the table of quests.",
            ),
            Check::Attribute { key, .. } => (
                key >= 1 && within(key, self.attributes + 1),
                "A dialogue asks for an attribute that is not in the table of attributes.",
            ),
        };
        if ok { Ok(()) } else { Err(lacks) }
    }
}
