//! The quests of one owner: a state and counters per quest, all kept in
//! storage reserved when the log is made.

mod flow;
mod input;
mod persist;

pub use flow::FlowError;
pub use persist::LoadError;

use crate::book::{Book, Condition};
use crate::ids::{MAX_OBJECTIVES, ObjectiveId, QuestId};
use std::rc::Rc;

/// Where a quest stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QuestState {
    /// Something it requires is not met.
    Locked,
    /// Offered, not taken.
    Available,
    Active,
    Completed,
    Failed,
    Abandoned,
}

const STATES: usize = 6;

impl QuestState {
    fn index(self) -> usize {
        self as usize
    }

    fn from_index(index: u8) -> Option<Self> {
        Some(match index {
            0 => Self::Locked,
            1 => Self::Available,
            2 => Self::Active,
            3 => Self::Completed,
            4 => Self::Failed,
            5 => Self::Abandoned,
            _ => return None,
        })
    }
}

/// What happened, for the game to show or answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Notice {
    /// A quest changed state.
    State(QuestId, QuestState),
    /// An objective's count moved.
    Progress(QuestId, ObjectiveId, i32),
    ObjectiveDone(QuestId, ObjectiveId),
    /// Every required objective is done: it can be turned in.
    Ready(QuestId),
}

/// Why a turn-in did not happen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TurnInError<E> {
    /// Not active, or an objective that is required is still open.
    NotReady,
    /// Delivering the reward was refused; the quest is as it was.
    Refused(E),
}

/// A count that the book already proved fits.
fn small(value: usize) -> u32 {
    let Ok(number) = u32::try_from(value) else {
        return u32::MAX;
    };
    number
}

fn small8(value: usize) -> u8 {
    let Ok(number) = u8::try_from(value) else {
        return u8::MAX;
    };
    number
}

/// The value, or zero when there is none.
fn read<T: Copy + Default>(value: Option<&T>) -> T {
    let Some(found) = value else {
        return T::default();
    };
    *found
}

/// Notices kept before the game takes them.
const NOTICE_LIMIT: usize = 1024;

#[derive(Debug)]
pub struct QuestLog {
    book: Rc<Book>,
    state: Vec<QuestState>,
    counters: Vec<[i32; MAX_OBJECTIVES]>,
    latched: Vec<u16>,
    /// When an active quest fails, or a finished repeatable one reopens.
    deadline: Vec<f64>,
    done_once: Vec<bool>,
    clock: f64,
    levels: Vec<i32>,
    lists: [Vec<u32>; STATES],
    place: Vec<u32>,
    notices: Vec<Notice>,
    lost: u32,
    delivering: bool,
}

impl QuestLog {
    #[must_use]
    pub fn new(book: Rc<Book>) -> Self {
        let count = book.len();
        let mut log = Self {
            state: vec![QuestState::Locked; count],
            counters: vec![[0; MAX_OBJECTIVES]; count],
            latched: vec![0; count],
            deadline: vec![f64::INFINITY; count],
            done_once: vec![false; count],
            clock: 0.0,
            levels: vec![0; book.level_keys],
            lists: std::array::from_fn(|_| Vec::with_capacity(count)),
            place: vec![0; count],
            notices: Vec::with_capacity(64),
            lost: 0,
            delivering: false,
            book,
        };
        for quest in 0..count {
            let number = small(quest);
            if let Some(list) = log.lists.first_mut() {
                if let Some(slot) = log.place.get_mut(quest) {
                    *slot = small(list.len());
                }
                list.push(number);
            }
        }
        for quest in 0..count {
            log.refresh(small(quest));
        }
        log.notices.clear();
        log
    }

    #[must_use]
    pub fn book(&self) -> &Rc<Book> {
        &self.book
    }

    #[must_use]
    pub fn state(&self, quest: QuestId) -> Option<QuestState> {
        self.state.get(usize::try_from(quest.0).ok()?).copied()
    }

    /// How many quests are in a state; no walk.
    #[must_use]
    pub fn count(&self, state: QuestState) -> usize {
        self.lists.get(state.index()).map_or(0, Vec::len)
    }

    /// The quests in a state, without looking at the others.
    pub fn quests_in(&self, state: QuestState) -> impl Iterator<Item = QuestId> + '_ {
        self.lists
            .get(state.index())
            .into_iter()
            .flatten()
            .map(|number| QuestId(*number))
    }

    /// The count of an objective of a quest, if there is one.
    #[must_use]
    pub fn progress(&self, quest: QuestId, objective: ObjectiveId) -> Option<i32> {
        let held = self.counters.get(usize::try_from(quest.0).ok()?)?;
        let def = self.book.get(quest)?;
        def.objectives.get(usize::from(objective.0))?;
        held.get(usize::from(objective.0)).copied()
    }

    #[must_use]
    pub fn objective_done(&self, quest: QuestId, objective: ObjectiveId) -> bool {
        let target = self
            .book
            .get(quest)
            .and_then(|def| def.objectives.get(usize::from(objective.0)))
            .map(|def| def.target);
        match (self.progress(quest, objective), target) {
            (Some(count), Some(target)) => count >= target,
            _ => false,
        }
    }

    /// Whether the game keeps an objective out of sight; false if there is no such objective.
    #[must_use]
    pub fn objective_hidden(&self, quest: QuestId, objective: ObjectiveId) -> bool {
        self.book
            .get(quest)
            .and_then(|def| def.objectives.get(usize::from(objective.0)))
            .is_some_and(|def| def.hidden)
    }

    /// Whether every required objective is done.
    #[must_use]
    pub fn ready(&self, quest: QuestId) -> bool {
        let Some(def) = self.book.get(quest) else {
            return false;
        };
        def.objectives.iter().enumerate().all(|(at, objective)| {
            let Ok(at) = u8::try_from(at) else {
                return false;
            };
            objective.optional || self.objective_done(quest, ObjectiveId(at))
        })
    }

    #[must_use]
    pub fn level(&self, key: crate::ids::LevelKey) -> i32 {
        let Some(level) = self.levels.get(key.0 as usize) else {
            return 0;
        };
        *level
    }

    /// Takes what happened since the last call.
    pub fn take_notices(&mut self, into: &mut Vec<Notice>) {
        into.append(&mut self.notices);
    }

    /// Notices dropped because the game did not take them.
    #[must_use]
    pub fn lost_notices(&self) -> u32 {
        self.lost
    }

    fn number(quest: QuestId) -> usize {
        quest.0 as usize
    }

    fn say(&mut self, notice: Notice) {
        if self.notices.len() >= NOTICE_LIMIT {
            self.lost = self.lost.saturating_add(1);
        } else {
            self.notices.push(notice);
        }
    }

    /// Moves a quest to a state, keeping the per-state lists.
    fn put(&mut self, quest: u32, to: QuestState) {
        let Some(from) = self.state.get(quest as usize).copied() else {
            return;
        };
        if from == to {
            return;
        }
        let Some(at) = self.place.get(quest as usize).map(|at| *at as usize) else {
            return;
        };
        if let Some(list) = self.lists.get_mut(from.index()) {
            list.swap_remove(at);
            if let Some(moved) = list.get(at).copied()
                && let Some(slot) = self.place.get_mut(moved as usize)
            {
                *slot = small(at);
            }
        }
        if let Some(list) = self.lists.get_mut(to.index()) {
            if let Some(slot) = self.place.get_mut(quest as usize) {
                *slot = small(list.len());
            }
            list.push(quest);
        }
        if let Some(slot) = self.state.get_mut(quest as usize) {
            *slot = to;
        }
        self.say(Notice::State(QuestId(quest), to));
    }

    /// Whether what a quest requires is met now.
    fn unlocked(&self, quest: u32) -> bool {
        let Some(def) = self.book.quests.get(quest as usize) else {
            return false;
        };
        def.requires.iter().all(|condition| match condition {
            Condition::Quest(other) => {
                self.done_once.get(Self::number(*other)).copied() == Some(true)
            }
            Condition::Level { key, at_least } => self.level(*key) >= *at_least,
        })
    }
}
