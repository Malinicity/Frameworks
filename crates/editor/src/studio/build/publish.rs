//! Putting a library into the project that runs it, with the scenes and
//! resources that name what changed in it.

use crate::storage::{Base, migration};
use crate::studio::run::project::{self as game, Game};
use builder::{Generation, Installed, Migration};
use compiler::Contract;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// What became of it.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// The project has the library. Scripts may still name something that is
    /// gone.
    Ready(Arc<Installed>, Vec<String>),
    /// Its scenes use something that changed. Nothing was published.
    Asks(Arc<Migration>),
}

/// A library and where it goes.
pub(in crate::studio) struct Publication<'p> {
    pub game: &'p Game,
    pub generation: &'p Generation,
    pub contract: &'p Contract,
    /// Where the editor keeps its own records.
    pub state: &'p Path,
    /// What its author allowed to be changed.
    pub allowed: Option<&'p Migration>,
    pub cancel: &'p AtomicBool,
}

/// Where the records of changed files are, in the folder of the editor.
const RECORDS: &str = "migrations";
const JOURNALS: &str = "journals";

fn scripts(made: &Migration) -> Vec<String> {
    let named = made.mentions.iter();
    named
        .map(|held| ["Names something that changed: ", held].concat())
        .collect()
}

impl Publication<'_> {
    fn install(&self) -> Result<Arc<Installed>, String> {
        game::prepare(self.game, self.generation, self.contract)
            .map(Arc::new)
            .map_err(|error| error.to_string())
    }

    pub fn run(&self) -> Result<Outcome, String> {
        let Game::Own(project) = self.game else {
            return Ok(Outcome::Ready(self.install()?, Vec::new()));
        };
        let dir = project.dir();
        let [records, journals] = [RECORDS, JOURNALS].map(|name| self.state.join(name));
        let sum = |held: &Contract| Base::of(held.text().as_bytes()).hash;
        let published = builder::published(dir).map_err(|error| error.to_string())?;
        let mut open = Vec::new();
        for held in migration::pending(&records, dir) {
            if published
                .as_ref()
                .is_some_and(|now| sum(now) == held.target)
            {
                held.settle().map_err(|error| error.message())?;
            } else if held.target == sum(self.contract) {
                open.push(held);
            } else {
                held.undo(&journals)?;
            }
        }
        let made = match &published {
            Some(old) => builder::migration(dir, (old, self.contract), self.cancel),
            None => Ok(Migration::default()),
        };
        let made = made.map_err(|error| error.to_string())?;
        if !made.is_empty() {
            if self.allowed.is_none_or(|held| held.edits != made.edits) {
                return Ok(Outcome::Asks(Arc::new(made)));
            }
            let target = sum(self.contract);
            let kept = migration::keep(&records, dir, target, &made.edits);
            let kept = kept.map_err(|error| error.message())?;
            if let Err(why) = migration::change(&journals, &made.edits) {
                kept.undo(&journals)?;
                return Err(why);
            }
            open.push(kept);
        }
        let installed = match self.install() {
            Ok(installed) => installed,
            Err(why) => {
                for held in &open {
                    held.undo(&journals)?;
                }
                return Err(why);
            }
        };
        let mut notes = scripts(&made);
        for held in &open {
            held.settle().map_err(|error| error.message())?;
            let folder = crate::storage::display(held.folder());
            notes.push(["What the scenes said before is kept in ", &folder].concat());
        }
        Ok(Outcome::Ready(installed, notes))
    }
}
