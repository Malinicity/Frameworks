//! Putting a library into the project that runs it, with the scenes and
//! resources that name what changed in it.

use crate::storage::{Base, migration};
use crate::studio::run::project::{self as game, Game, Scratch};
use builder::{Generation, Installed, Migration, PreviewFile};
use compiler::Contract;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The files of the project a preview is shown with: it has none of its own.
#[derive(Debug, Default)]
pub(in crate::studio) struct Assets {
    /// The engine, which says what a binary resource among the files uses.
    pub engine: PathBuf,
    /// The project chosen in Preferences.
    pub project: Option<PathBuf>,
    pub files: Vec<PreviewFile>,
}

/// An installed library, with the folder it is alone in when it was made for
/// a preview. Whatever runs the game holds this for as long as it lives.
#[derive(Debug)]
pub struct Library {
    // Fields are dropped in order: the library is let go of before its folder
    // is removed.
    pub installed: Installed,
    pub(in crate::studio) scratch: Option<Scratch>,
    /// The store copy has the symbols a debugger reads, and a later build
    /// removes the generations nobody holds.
    pub(in crate::studio) _built: Generation,
}

/// What became of it.
#[derive(Clone, Debug)]
pub enum Outcome {
    /// The project has the library. Scripts may still name something that is
    /// gone.
    Ready(Arc<Library>, Vec<String>),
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
    /// What a preview takes from the project; nothing else reads it.
    pub assets: &'p Assets,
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
    /// The library in its place, and a line for each file of the project a
    /// preview goes without.
    fn install(&self) -> Result<(Arc<Library>, Vec<String>), String> {
        // Held from here on, so a preview that fails leaves no folder either.
        let preview = match self.game {
            Game::Preview(dir) => Some((dir, Scratch::new(dir.clone()))),
            Game::Own(_) | Game::Sandbox(_) => None,
        };
        let installed = game::prepare(self.game, self.generation, self.contract)
            .map_err(|error| error.to_string())?;
        let mut withheld = Vec::new();
        if let Some((dir, _)) = &preview {
            let Assets {
                engine,
                project,
                files,
            } = self.assets;
            let project = project.as_deref();
            let without = builder::preview_assets(engine, project, dir, files, self.cancel)
                .map_err(|error| error.to_string())?;
            withheld.extend(without.iter().map(ToString::to_string));
        }
        let scratch = preview.map(|(_, scratch)| scratch);
        let library = Library {
            installed,
            scratch,
            _built: self.generation.clone(),
        };
        Ok((Arc::new(library), withheld))
    }

    pub fn run(&self) -> Result<Outcome, String> {
        let Game::Own(project) = self.game else {
            let (library, withheld) = self.install()?;
            return Ok(Outcome::Ready(library, withheld));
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
        // What was not looked into cannot be allowed.
        if made.blocked() {
            return Ok(Outcome::Asks(Arc::new(made)));
        }
        if !made.is_empty() {
            // Its edits say every file as it was, so a change asks again.
            if self.allowed.is_none_or(|held| held != &made) {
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
            // The project that takes the library has its own files.
            Ok((installed, _)) => installed,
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
