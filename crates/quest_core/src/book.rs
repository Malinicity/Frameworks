//! The quests of a game, fixed when the table is built, and what is looked
//! up by key so that an input touches only the quests that name it.

use crate::ids::{EventKey, LevelKey, MAX_OBJECTIVES, QuestId, RewardId};
use snapshot::{Moved, Names};

mod naming;
mod text;

pub use text::QuestText;

/// How the objectives of a quest are taken.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    /// In any order.
    All,
    /// One after another: an objective counts only when the earlier ones
    /// that are not optional are done.
    Sequential,
}

/// What makes an objective count.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Goal {
    /// Each event of the key counts once (or by its amount): an edge.
    Event(EventKey),
    /// The level reaches the target: it follows the level down again unless
    /// `latch`, which keeps it done once reached.
    Level { key: LevelKey, latch: bool },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ObjectiveDef {
    pub goal: Goal,
    /// Count to reach, at least one.
    pub target: i32,
    pub optional: bool,
    pub hidden: bool,
}

/// What a quest asks before it is offered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Condition {
    /// The quest has been completed.
    Quest(QuestId),
    /// The level is at least this.
    Level { key: LevelKey, at_least: i32 },
}

/// What fails an active quest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Failure {
    Event(EventKey),
    Level { key: LevelKey, at_least: i32 },
}

/// What the player may do with a quest under way.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Abandon {
    Forbidden,
    /// Progress is lost.
    Reset,
    /// Progress is kept for the next time.
    Keep,
}

#[derive(Clone, Debug)]
pub struct QuestDef {
    pub requires: Vec<Condition>,
    pub objectives: Vec<ObjectiveDef>,
    pub mode: Mode,
    pub fail_when: Vec<Failure>,
    /// Seconds after accepting before it fails.
    pub time_limit: Option<f64>,
    pub abandon: Abandon,
    /// Seconds after completing or failing before it can be offered again.
    pub repeat_after: Option<f64>,
    pub reward: Option<RewardId>,
}

/// Why a quest table was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BookError {
    /// No objectives, more than `MAX_OBJECTIVES`, none required, or a target below one.
    Objectives(QuestId),
    /// A condition names a quest that does not exist.
    UnknownQuest(QuestId),
    /// The quests require each other in a circle.
    Cycle(QuestId),
    /// A time that is not a positive finite number of seconds.
    BadTime(QuestId),
    TooMany,
}

/// An objective that an event of a key feeds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hook {
    pub quest: u32,
    pub objective: u8,
}

#[derive(Clone, Debug, Default)]
pub struct Book {
    pub(crate) quests: Vec<QuestDef>,
    pub(crate) by_event: ByEvent<Hook>,
    pub(crate) fail_by_event: ByEvent<u32>,
    pub(crate) by_level: Vec<Vec<u32>>,
    pub(crate) dependents: Vec<Vec<u32>>,
    pub(crate) timed: Vec<u32>,
    pub(crate) repeatable: Vec<u32>,
    pub(crate) level_keys: usize,
    schema: u64,
    pub(crate) quest_names: Names<QuestId>,
    pub(crate) level_names: Names<LevelKey>,
    objective_names: Vec<Names<u8>>,
    pub(crate) moved_objectives: Moved,
    texts: text::Texts,
}

impl Book {
    /// The signature of the content this book was built for; zero when it has none. Only a
    /// journal of the earlier form, which names nothing, is checked against it.
    #[must_use]
    pub const fn schema(&self) -> u64 {
        self.schema
    }

    /// The same book bound to the signature of its content.
    #[must_use]
    pub const fn with_schema(mut self, schema: u64) -> Self {
        self.schema = schema;
        self
    }

    #[must_use]
    pub fn get(&self, quest: QuestId) -> Option<&QuestDef> {
        self.quests.get(usize::try_from(quest.0).ok()?)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.quests.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.quests.is_empty()
    }
}

/// Collects quests, then checks them together.
#[derive(Debug, Default)]
pub struct BookBuilder {
    quests: Vec<QuestDef>,
}

/// What waits for an event, by key. The keys of gameplay tags are small numbers and those of the
/// game's own events carry a high bit with their row, so each kind has its own dense list: a key
/// never sizes a list by its value.
#[derive(Clone, Debug)]
pub(crate) struct ByEvent<T> {
    tags: Vec<Vec<T>>,
    local: Vec<Vec<T>>,
}

impl<T> Default for ByEvent<T> {
    fn default() -> Self {
        Self {
            tags: Vec::new(),
            local: Vec::new(),
        }
    }
}

impl<T> ByEvent<T> {
    pub(crate) fn of(&self, key: EventKey) -> &[T] {
        let (list, at) = if key.is_local() {
            (&self.local, key.row())
        } else {
            (&self.tags, key.0)
        };
        usize::try_from(at)
            .ok()
            .and_then(|at| list.get(at))
            .map_or(&[], Vec::as_slice)
    }

    fn slot(&mut self, key: EventKey) -> Option<&mut Vec<T>> {
        let (list, at) = if key.is_local() {
            (&mut self.local, key.row())
        } else {
            (&mut self.tags, key.0)
        };
        grow(list, usize::try_from(at).ok()?)
    }
}

fn grow<T: Default>(table: &mut Vec<T>, index: usize) -> Option<&mut T> {
    if table.len() <= index {
        table.resize_with(index + 1, T::default);
    }
    table.get_mut(index)
}

impl BookBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, quest: QuestDef) -> Result<QuestId, BookError> {
        let id = u32::try_from(self.quests.len()).map_err(|_| BookError::TooMany)?;
        self.quests.push(quest);
        Ok(QuestId(id))
    }

    fn check(&self, number: usize, quest: &QuestDef) -> Result<(), BookError> {
        let id = QuestId(u32::try_from(number).map_err(|_| BookError::TooMany)?);
        let required = quest
            .objectives
            .iter()
            .filter(|objective| !objective.optional)
            .count();
        if quest.objectives.len() > MAX_OBJECTIVES
            || required == 0
            || quest
                .objectives
                .iter()
                .any(|objective| objective.target < 1)
        {
            return Err(BookError::Objectives(id));
        }
        let good = |time: Option<f64>| time.is_none_or(|time| time.is_finite() && time > 0.0);
        if !good(quest.time_limit) || !good(quest.repeat_after) {
            return Err(BookError::BadTime(id));
        }
        for condition in &quest.requires {
            if let Condition::Quest(other) = condition
                && usize::try_from(other.0).map_or(true, |at| at >= self.quests.len())
            {
                return Err(BookError::UnknownQuest(*other));
            }
        }
        Ok(())
    }

    fn requires_of(&self, number: usize) -> impl Iterator<Item = usize> + '_ {
        self.quests
            .get(number)
            .into_iter()
            .flat_map(|quest| quest.requires.iter())
            .filter_map(|condition| match condition {
                Condition::Quest(other) => usize::try_from(other.0).ok(),
                Condition::Level { .. } => None,
            })
    }

    /// Finds a quest that is part of a circle of requirements.
    fn cycle(&self) -> Option<usize> {
        let mut left: Vec<usize> = (0..self.quests.len())
            .map(|number| self.requires_of(number).count())
            .collect();
        let mut ready: Vec<usize> = (0..left.len())
            .filter(|n| left.get(*n) == Some(&0))
            .collect();
        let mut done = 0;
        while let Some(done_quest) = ready.pop() {
            done += 1;
            for number in 0..self.quests.len() {
                let uses = self
                    .requires_of(number)
                    .filter(|other| *other == done_quest)
                    .count();
                if let Some(count) = left.get_mut(number).filter(|_| uses > 0) {
                    *count -= uses;
                    if *count == 0 {
                        ready.push(number);
                    }
                }
            }
        }
        (done < self.quests.len())
            .then(|| left.iter().position(|count| *count > 0))
            .flatten()
    }

    pub fn build(self) -> Result<Book, BookError> {
        for (number, quest) in self.quests.iter().enumerate() {
            self.check(number, quest)?;
        }
        if let Some(number) = self.cycle() {
            return Err(BookError::Cycle(QuestId(
                u32::try_from(number).map_err(|_| BookError::TooMany)?,
            )));
        }
        let mut book = Book::default();
        for (number, quest) in self.quests.iter().enumerate() {
            let id = u32::try_from(number).map_err(|_| BookError::TooMany)?;
            for (at, def) in quest.objectives.iter().enumerate() {
                let objective = u8::try_from(at).map_err(|_| BookError::TooMany)?;
                match def.goal {
                    Goal::Event(key) => {
                        let slot = book.by_event.slot(key).ok_or(BookError::TooMany)?;
                        slot.push(Hook {
                            quest: id,
                            objective,
                        });
                    }
                    Goal::Level { key, .. } => {
                        let slot =
                            grow(&mut book.by_level, key.0 as usize).ok_or(BookError::TooMany)?;
                        slot.push(id);
                    }
                }
            }
            for condition in &quest.requires {
                match condition {
                    Condition::Quest(other) => {
                        let slot = grow(&mut book.dependents, other.0 as usize)
                            .ok_or(BookError::TooMany)?;
                        slot.push(id);
                    }
                    Condition::Level { key, .. } => {
                        let slot =
                            grow(&mut book.by_level, key.0 as usize).ok_or(BookError::TooMany)?;
                        slot.push(id);
                    }
                }
            }
            for failure in &quest.fail_when {
                match failure {
                    Failure::Event(key) => {
                        let slot = book.fail_by_event.slot(*key).ok_or(BookError::TooMany)?;
                        slot.push(id);
                    }
                    Failure::Level { key, .. } => {
                        let slot =
                            grow(&mut book.by_level, key.0 as usize).ok_or(BookError::TooMany)?;
                        slot.push(id);
                    }
                }
            }
            if quest.time_limit.is_some() {
                book.timed.push(id);
            }
            if quest.repeat_after.is_some() {
                book.repeatable.push(id);
            }
        }
        for users in &mut book.by_level {
            users.sort_unstable();
            users.dedup();
        }
        book.level_keys = book.by_level.len();
        book.quests = self.quests;
        Ok(book)
    }
}
