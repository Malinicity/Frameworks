//! What the buttons of a modal decision do.

use super::{Action, Dialog, Unfinished};
use crate::storage::journal::{self, Recovered};
use crate::storage::{Base, Disk, StoreError};
use crate::studio::{Message, Studio};
use iced::Task;
use std::path::{Path, PathBuf};

impl Studio {
    pub(super) fn confirm_dialog(&mut self) -> Task<Message> {
        match self.files.dialog.take() {
            Some(Dialog::Confirm {
                key,
                after,
                path,
                expect,
                ..
            }) => self.publish(key, after, path, expect),
            Some(Dialog::Conflict {
                key,
                after,
                path,
                observed,
            }) => self.publish(key, after, path, observed),
            Some(Dialog::Unsaved { key, after }) => self.save(key, after),
            Some(Dialog::Startup(order)) => self.write_startup(*order),
            Some(Dialog::Report(pending)) => self.retry_report(*pending),
            Some(Dialog::Unverified { key }) => self.verify_publication(key),
            Some(Dialog::Upgrade {
                key,
                after,
                path,
                expect,
            }) => self.publish_with(key, after, path, expect, true),
            Some(Dialog::DeleteGraph { tab }) => self.delete_graph(tab),
            Some(Dialog::Revert(question)) => self.confirm_revert(&question),
            Some(Dialog::Merge(review)) => self.confirm_merge(review),
            Some(Dialog::Impact { key, plan }) => {
                self.confirm_impact(key, *plan);
                Task::none()
            }
            Some(Dialog::Replace(delivery)) => {
                self.write_delivery(*delivery);
                Task::none()
            }
            Some(Dialog::Rows(sheet)) => {
                match sheet.plan {
                    Some(plan) => self.confirm_impact(sheet.key, plan),
                    None => self.files.dialog = Some(Dialog::Rows(sheet)),
                }
                Task::none()
            }
            Some(Dialog::Spread(spread)) => self.spread(*spread),
            Some(held @ Dialog::Migrate(_)) => {
                self.files.dialog = Some(held);
                self.build_message(crate::studio::build::Msg::Migrate(true))
            }
            Some(Dialog::Unproven { journal, seal, .. }) => self.adopt_journal(journal, seal),
            other => {
                self.files.dialog = other;
                Task::none()
            }
        }
    }

    pub(super) fn cancel_dialog(&mut self) {
        // A record whose origin is not shown stays where it is, and is asked
        // about again when the interrupted saves are recovered.
        match self.files.dialog.take() {
            Some(Dialog::Merge(_)) => self.status = "Merge cancelled",
            Some(Dialog::Startup(order)) => self.startup_declined(&order),
            Some(Dialog::Report(_)) => self.status = "The migration report was not written",
            Some(held @ Dialog::Migrate(_)) => {
                self.files.dialog = Some(held);
                // It starts no work: the library that is there stays.
                drop(self.migrate(false));
            }
            _ => {}
        }
        // Cancelling any step of an exit cancels the exit as a whole, and so
        // does a project that waited for another to be closed.
        self.files.discarded.clear();
        self.files.exiting = false;
        self.hub.abandon_switch();
    }

    /// The user allowed the set of an unproven journal to be finished.
    fn adopt_journal(&mut self, journal: PathBuf, seal: Base) -> Task<Message> {
        let Some(journals) = self.files.journals.clone() else {
            return Task::none();
        };
        let lost = lost(&journal);
        self.status = "Finishing an interrupted save…";
        self.files.unfinished = Unfinished::Recovering;
        self.background(lost, move || {
            let outcome = journal::adopt(&Disk, &journals, &journal, seal);
            Action::Journals(Vec::from([outcome]))
        })
    }

    /// The user set the journal aside: nothing it names is touched.
    pub(super) fn set_journal_aside(&mut self) -> Task<Message> {
        let (Some(Dialog::Unproven { journal, .. }), Some(journals)) =
            (self.files.dialog.take(), self.files.journals.clone())
        else {
            return Task::none();
        };
        let lost = lost(&journal);
        self.status = "The record was set aside";
        self.files.unfinished = Unfinished::Recovering;
        self.background(lost.clone(), move || {
            let result = journal::decline(&journals, &journal);
            Action::Journals(result.err().map_or_else(Vec::new, |error| {
                Vec::from([Recovered::Deferred {
                    path: journal,
                    error,
                }])
            }))
        })
    }
}

fn lost(journal: &Path) -> Action {
    Action::Journals(Vec::from([Recovered::Deferred {
        path: journal.to_path_buf(),
        error: StoreError::Interrupted,
    }]))
}
