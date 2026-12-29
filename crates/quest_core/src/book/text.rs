//! What a game shows of its quests. It is no part of what a quest asks, so
//! nothing saved depends on it.

use super::{Book, BookError};
use crate::ids::{ObjectiveId, QuestId};

/// The words of one quest, as its content writes them; empty where it says nothing.
#[derive(Clone, Copy, Debug)]
pub struct QuestText<'a> {
    pub quest: QuestId,
    pub title: &'a str,
    pub description: &'a str,
    /// One for each objective of the quest, in their order.
    pub objectives: &'a [&'a str],
}

#[derive(Clone, Debug, Default)]
struct Words {
    title: Box<str>,
    description: Box<str>,
    objectives: Vec<Box<str>>,
}

/// The words of the quests, by number; quests past the last one given have none.
#[derive(Clone, Debug, Default)]
pub(super) struct Texts(Vec<Words>);

impl Book {
    /// The same book with the words of the quests listed. Refused for a quest the book does
    /// not have, or without one text for each of its objectives.
    pub fn with_texts(mut self, texts: &[QuestText<'_>]) -> Result<Self, BookError> {
        let mut held = vec![Words::default(); self.len()];
        for text in texts {
            let quest = self
                .get(text.quest)
                .ok_or(BookError::UnknownQuest(text.quest))?;
            if quest.objectives.len() != text.objectives.len() {
                return Err(BookError::Objectives(text.quest));
            }
            let slot = usize::try_from(text.quest.0)
                .ok()
                .and_then(|at| held.get_mut(at))
                .ok_or(BookError::UnknownQuest(text.quest))?;
            *slot = Words {
                title: text.title.into(),
                description: text.description.into(),
                objectives: text
                    .objectives
                    .iter()
                    .map(|words| (*words).into())
                    .collect(),
            };
        }
        self.texts = Texts(held);
        Ok(self)
    }

    fn words(&self, quest: QuestId) -> Option<&Words> {
        self.texts.0.get(usize::try_from(quest.0).ok()?)
    }

    /// The name a player reads; empty when the content gives none.
    #[must_use]
    pub fn title(&self, quest: QuestId) -> &str {
        self.words(quest).map_or("", |words| &words.title)
    }

    #[must_use]
    pub fn description(&self, quest: QuestId) -> &str {
        self.words(quest).map_or("", |words| &words.description)
    }

    #[must_use]
    pub fn objective_text(&self, quest: QuestId, objective: ObjectiveId) -> &str {
        self.words(quest)
            .and_then(|words| words.objectives.get(usize::from(objective.0)))
            .map_or("", |words| words)
    }
}
