//! The list of actions one call of the runner asks its dialogue for and runs.

use dialogue_core::{Action, MAX_ACTIONS};

/// One list, reserved once and lent for the length of a call. While it is lent the actions are
/// running and their notifications may call back into the runner: there is no second list, so
/// such a call is refused before it touches the session that waits for them.
#[derive(Default)]
pub(super) struct Actions {
    held: Vec<Action>,
    lent: bool,
}

impl Actions {
    pub(super) fn is_lent(&self) -> bool {
        self.lent
    }

    /// The empty list with room for every action of a call; `None` while it is out.
    pub(super) fn lend(&mut self) -> Option<Vec<Action>> {
        if self.lent {
            return None;
        }
        self.lent = true;
        let mut list = std::mem::take(&mut self.held);
        list.reserve_exact(MAX_ACTIONS);
        Some(list)
    }

    /// Take the list back, on success and on refusal alike; nothing it held is kept.
    pub(super) fn give_back(&mut self, mut list: Vec<Action>) {
        list.clear();
        self.held = list;
        self.lent = false;
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Actions, MAX_ACTIONS};

    #[test]
    fn the_same_room_is_lent_again_and_never_twice_at_once() {
        let mut actions = Actions::default();
        let first = actions.lend().map(|mut list| {
            list.extend((0..).map(Action::StartQuest).take(MAX_ACTIONS));
            assert!(actions.is_lent() && actions.lend().is_none());
            let room = (list.as_ptr(), list.capacity());
            actions.give_back(list);
            room
        });
        assert!(first.is_some_and(|(_, capacity)| capacity >= MAX_ACTIONS));
        for _ in 0..3 {
            let again = actions.lend().map(|list| {
                assert!(list.is_empty());
                let room = (list.as_ptr(), list.capacity());
                actions.give_back(list);
                room
            });
            assert_eq!(again, first);
        }
    }
}
