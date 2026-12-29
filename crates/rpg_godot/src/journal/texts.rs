//! What a quest screen or tracker lists and reads. The words are those of the quest tables,
//! translated by the engine where the game has a translation of them.

use super::{QuestJournal, state_of};
use crate::content::{current, whole};
use godot::prelude::*;
use quest_core::{ObjectiveId, QuestId};

impl QuestJournal {
    /// The quest of this name, with the content that holds it.
    fn named(&self, name: &StringName) -> Option<(std::rc::Rc<crate::content::Content>, QuestId)> {
        let content = current(&self.content)?;
        let id = content.quest(&name.to_string())?;
        Some((content, id))
    }

    fn translated(&self, words: &str) -> GString {
        // Nothing to say is never looked up: a catalog keeps its own header under it.
        if words.is_empty() {
            GString::new()
        } else {
            self.base().tr(words)
        }
    }
}

#[godot_api(secondary)]
impl QuestJournal {
    /// The quests in a state (numbered as in `quest_state`), in the order of their table.
    #[func]
    pub fn quest_names(&self, state: i64) -> PackedStringArray {
        let (Some(log), Some(content), Some(wanted)) =
            (self.fresh_log(), current(&self.content), state_of(state))
        else {
            return PackedStringArray::new();
        };
        let log = log.borrow();
        content
            .quests
            .iter()
            .filter(|(_, id)| log.state(*id) == Some(wanted))
            .map(|(name, _)| GString::from(*name))
            .collect()
    }

    /// The `Title` of the quest, translated; empty when its row has none.
    #[func]
    pub fn quest_title(&self, name: StringName) -> GString {
        self.named(&name)
            .map_or_else(GString::new, |(content, id)| {
                self.translated(content.book.title(id))
            })
    }

    /// The `Description` of the quest, translated; empty when its row has none.
    #[func]
    pub fn quest_description(&self, name: StringName) -> GString {
        self.named(&name)
            .map_or_else(GString::new, |(content, id)| {
                self.translated(content.book.description(id))
            })
    }

    #[func]
    pub fn objective_count(&self, name: StringName) -> i64 {
        self.named(&name).map_or(0, |(content, id)| {
            let quest = content.book.get(id);
            quest.map_or(0, |quest| whole(quest.objectives.len()))
        })
    }

    /// The `Text` of the objective at `objective`, translated; empty when its row has none.
    #[func]
    pub fn objective_text(&self, name: StringName, objective: i64) -> GString {
        let (Some((content, id)), Ok(objective)) = (self.named(&name), u8::try_from(objective))
        else {
            return GString::new();
        };
        self.translated(content.book.objective_text(id, ObjectiveId(objective)))
    }

    /// The count the objective at `objective` asks for; 0 when there is none.
    #[func]
    pub fn objective_target(&self, name: StringName, objective: i64) -> i64 {
        let (Some((content, id)), Ok(objective)) = (self.named(&name), usize::try_from(objective))
        else {
            return 0;
        };
        content
            .book
            .get(id)
            .and_then(|quest| quest.objectives.get(objective))
            .map_or(0, |held| i64::from(held.target))
    }
}
