//! What a deletion would leave saying a name that is gone: every document of the project
//! is looked through, closed ones included, and nothing is deleted while one still says it.

use super::Hit;
use crate::storage;
use crate::studio::Studio;
use crate::studio::workspace::Document;
use visual::authoring::uses::{Names, left_behind};
use visual::authoring::{Authoring, Plan, Refactor, across};

const USED: &str = "Still used elsewhere · nothing was deleted · see Search";
const UNKNOWN: &str = "Whether it is used elsewhere cannot be told · nothing was deleted";

impl Studio {
    /// Commit a plan the user has confirmed, including what it removes.
    pub(in crate::studio) fn confirm_impact(&mut self, key: u64, plan: Plan) {
        match self.workspace.commit(key, plan) {
            Ok(_) => {
                self.status = "Change applied · Ctrl+Z restores what it removed";
                self.declarations.forget_buffers();
                self.refresh_selection_keeping_symbol();
            }
            Err(error) => self.refuse(error.message()),
        }
    }

    /// Whether `refactor` on the document of `key` would take away a name that a
    /// definition of the project still says. When it would, the uses are listed and the
    /// refactor is not to be committed. A rename takes nothing: what says it follows.
    pub(in crate::studio) fn kept_by_uses(&mut self, key: u64, refactor: &Refactor) -> bool {
        let takes = matches!(
            refactor,
            Refactor::Delete(_)
                | Refactor::DeleteFunction(_)
                | Refactor::DeleteVariable(_)
                | Refactor::SetContent { .. }
        );
        if !takes {
            return false;
        }
        let (status, rows) = match self.stranded(key, refactor) {
            Ok(rows) if rows.is_empty() => return false,
            Ok(rows) => (USED, rows),
            Err(why) => (UNKNOWN, Vec::from([why])),
        };
        self.refuse(status);
        let rows = rows.into_iter().map(|label| Hit { label, place: None });
        let title = String::from("Still used, so not deleted");
        // The list is shown without taking the keyboard from what was being done.
        drop(self.show_rows(title, rows.collect()));
        true
    }

    /// The uses that committing `refactor` would leave behind, tried on a copy.
    fn stranded(&self, key: u64, refactor: &Refactor) -> Result<Vec<String>, String> {
        let Some(changed) = self.workspace.get(key) else {
            return Ok(Vec::new());
        };
        let before = Names::of(changed.authoring());
        let mut after = across::copy(changed.authoring())?;
        let planned = after.plan(refactor);
        // What cannot be planned is refused where it is committed.
        if planned.and_then(|plan| after.commit(plan)).is_err() {
            return Ok(Vec::new());
        }
        if !before.lost(&Names::of(&after)) {
            return Ok(Vec::new());
        }
        let closed = self.closed_documents()?;
        let open = self.project_documents();
        let mut names = Vec::from([Document::name(changed).to_owned()]);
        let mut held: Vec<&Authoring> = Vec::from([&after]);
        for other in open.into_iter().filter(|other| other.key() != key) {
            names.push(Document::name(other).to_owned());
            held.push(other.authoring());
        }
        for (path, other) in &closed {
            names.push(storage::display(path));
            held.push(other);
        }
        let used = left_behind(&[before], &held)?;
        let rows = used.into_iter().map(|used| {
            let at = names.get(used.document).map_or("?", |name| name);
            [&used.name, " is used by ", at, ": ", &used.place].concat()
        });
        Ok(rows.collect())
    }
}
