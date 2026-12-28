//! The names saved journals call the content by, and the ones it moved.

use super::Book;
use crate::ids::{LevelKey, QuestId};
use snapshot::{Moved, NameError, Names};

impl Book {
    /// The same book with the names saved journals call its quests by.
    pub fn with_quest_names(mut self, names: &[(&str, QuestId)]) -> Result<Self, NameError> {
        if names.iter().any(|(_, id)| self.get(*id).is_none()) {
            return Err(NameError::Unmatched);
        }
        self.quest_names.set(names)?;
        Ok(self)
    }

    /// The same book with the name of every objective of the quests listed, in their order. A
    /// name is what a journal keeps the objective's progress under.
    pub fn with_objective_names(
        mut self,
        quests: &[(QuestId, &[&str])],
    ) -> Result<Self, NameError> {
        let mut held: Vec<Names<u8>> = vec![Names::default(); self.len()];
        for (quest, names) in quests {
            let count = self.get(*quest).map(|def| def.objectives.len());
            if count != Some(names.len()) {
                return Err(NameError::Unmatched);
            }
            let numbered: Vec<(&str, u8)> = names.iter().copied().zip(0..).collect();
            let at = usize::try_from(quest.0).map_err(|_| NameError::Unmatched)?;
            held.get_mut(at)
                .ok_or(NameError::Unmatched)?
                .set(&numbered)?;
        }
        self.objective_names = held;
        Ok(self)
    }

    /// The same book with the names saved journals call the levels by.
    pub fn with_level_names(mut self, names: &[(&str, LevelKey)]) -> Result<Self, NameError> {
        self.level_names.set(names)?;
        Ok(self)
    }

    /// Quests renamed or removed since journals were written: old name and new name, where an
    /// empty new name drops the quest from a journal.
    #[must_use]
    pub fn with_moved_quests(mut self, rows: &[(&str, &str)]) -> Self {
        self.quest_names.set_moved(rows);
        self
    }

    /// Objectives renamed or removed, as quests are; an objective stays in its quest.
    #[must_use]
    pub fn with_moved_objectives(mut self, rows: &[(&str, &str)]) -> Self {
        self.moved_objectives = Moved::new(rows);
        self
    }

    /// Levels renamed or removed, as quests are.
    #[must_use]
    pub fn with_moved_levels(mut self, rows: &[(&str, &str)]) -> Self {
        self.level_names.set_moved(rows);
        self
    }

    #[must_use]
    pub fn quest_name(&self, quest: QuestId) -> Option<&str> {
        self.quest_names.name(quest)
    }

    pub(crate) fn objective_names(&self, quest: usize) -> Option<&Names<u8>> {
        self.objective_names.get(quest)
    }
}
