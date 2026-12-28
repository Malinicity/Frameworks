//! A change that reached several documents is undone and redone in all of them at once.

use super::{Version, Workspace};

/// How many such changes are remembered.
const KEPT: usize = 64;

/// What one document was before the change, and what it became.
#[derive(Clone, Debug)]
pub struct Linked {
    pub key: u64,
    pub before: Version,
    pub after: Version,
}

impl Workspace {
    pub fn link(&mut self, members: Vec<Linked>) {
        if self.linked.len() == KEPT {
            self.linked.remove(0);
        }
        self.linked.push(members);
    }

    /// After a step of history took the document `key` from `from`, take the other
    /// documents of the same change along. One edited since stays as it is, and a build
    /// says what no longer matches.
    pub(super) fn follow_linked(&mut self, key: u64, from: &Version) {
        let Some(to) = self.get(key).map(super::Document::version) else {
            return;
        };
        let found = self.linked.iter().find_map(|members| {
            let own = members.iter().find(|held| held.key == key)?;
            let undone = own.after == *from && own.before == to;
            let redone = own.before == *from && own.after == to;
            (undone || redone).then_some((members.clone(), undone))
        });
        let Some((members, undone)) = found else {
            return;
        };
        for member in members.iter().filter(|held| held.key != key) {
            let expected = if undone {
                &member.after
            } else {
                &member.before
            };
            let held = self.get_mut(member.key);
            let Some(document) = held.filter(|held| held.version() == *expected) else {
                continue;
            };
            let stepped = if undone {
                document.undo()
            } else {
                document.redo()
            };
            if stepped.is_ok() {
                self.settle_tabs(member.key);
            }
        }
    }
}
