//! The library last built for each project. Composing a scene loads it before the project
//! holds it, so that a class can be placed as soon as it is built.

use super::{Generation, Store};
use crate::paths;
use compiler::Fnv;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The folder of the state of Frameworks where the builds are kept.
pub(crate) const BUILDS: &str = "build";
const BUILT: &str = "built";

impl Store {
    /// One record for each project, named by where the project is.
    fn record_of(&self, project: &Path) -> io::Result<PathBuf> {
        let held = fs::canonicalize(project)?;
        let mut sum = Fnv::new();
        sum.blob(held.to_string_lossy().as_bytes());
        let name = sum.finish().to_string();
        Ok(self.root.join(BUILT).join(name))
    }

    /// Say that `generation` is what was last built for the project of this store.
    pub(super) fn remember_built(&self, generation: &Generation) {
        let Some(project) = &self.project else {
            return;
        };
        let said = [
            generation.number().to_string(),
            String::from(generation.identity()),
        ]
        .join("\n");
        let written = self.record_of(project).and_then(|record| {
            fs::create_dir_all(self.root.join(BUILT))?;
            fs::write(record, said)
        });
        // The build stands; only composing before publishing goes without it.
        if let Err(error) = written {
            paths::tell("the build is not remembered for its scenes", &error);
        }
    }

    /// What was last built for `project`, when the store still holds that very library.
    pub(crate) fn built_for(&self, project: &Path) -> Option<Generation> {
        let record = self.record_of(project).ok()?;
        let said = fs::read_to_string(record).ok()?;
        let (number, identity) = said.split_once('\n')?;
        let found = self.read(number.parse().ok()?).ok()?;
        (found.identity() == identity).then_some(found)
    }
}
