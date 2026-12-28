//! Taking a document that was read into the editor, from the chooser or as the
//! startup document of a project.

use crate::storage::{self, Alias, Loaded, StoreError};
use crate::studio::build::Line;
use crate::studio::build::project::Folder;
use crate::studio::workspace::Binding;
use crate::studio::{Message, Studio};
use builder::Level;
use iced::Task;

const EXTERNAL: &str =
    "The document is open from outside the project · close that tab and open the project again";
const TWIN: &str = "Another open document has the same identity · see Output";
const RECOVERING: &str = "Wait for the recovery of these files to finish";

impl Studio {
    /// Show `loaded`: the tab that already holds that file, left as it is, or a
    /// new one. `project` is the project it is the startup document of. Nothing
    /// changes when it is refused.
    pub(in crate::studio) fn integrate(
        &mut self,
        loaded: &Loaded,
        project: Option<&Folder>,
    ) -> Result<Task<Message>, &'static str> {
        let recovering = self.hub.recovering_root().and_then(Folder::of);
        if recovering.is_some_and(|folder| folder.holds(&loaded.path)) {
            return Err(RECOVERING);
        }
        let mut existing = None;
        for document in self.workspace.documents() {
            let Some(path) = document.path() else {
                continue;
            };
            match storage::compare_files(path, &loaded.path) {
                Alias::Same => {
                    let outside = project.is_some_and(|folder| !folder.holds(path));
                    existing = Some((document.key(), outside));
                    break;
                }
                Alias::Unknown => return Err(StoreError::Busy.message()),
                Alias::Distinct => {}
            }
        }
        // The example, or what stood for the last closed document, makes way
        // for what is opened from the hub.
        let spare = self
            .confined()
            .then(|| self.workspace.placeholder())
            .flatten();
        let (from, visit) = (self.workspace.active.document(), self.visit());
        let (status, opened) = match existing {
            Some((_, true)) => return Err(EXTERNAL),
            Some((key, false)) => {
                self.workspace.activate(key);
                ("That file is already open", false)
            }
            None => (self.adopt(loaded)?, true),
        };
        let mut tasks = Vec::new();
        if let Some(key) = spare.filter(|key| *key != self.workspace.active.document()) {
            tasks.push(self.remove_document(key));
        }
        if project.is_some() && self.workspace.get(from).is_some() {
            self.remember(visit);
        }
        self.hub.show_workspace();
        tasks.push(self.note_recent(&loaded.path));
        tasks.push(self.shown(status));
        if opened {
            let folder = project.cloned().or_else(|| self.project_folder());
            self.refresh_borrowed(folder.as_ref());
            tasks.push(self.awaited());
        }
        Ok(Task::batch(tasks))
    }

    /// Open `loaded` as a new document, and say what is to be said of it.
    fn adopt(&mut self, loaded: &Loaded) -> Result<&'static str, &'static str> {
        // Two files with one identity are told apart by nothing else: it is
        // said, and neither is changed.
        let twin = self
            .workspace
            .documents()
            .iter()
            .filter(|held| held.id() == loaded.document.id)
            .find_map(|held| held.path().map(storage::display));
        let name = match loaded.path.file_stem() {
            Some(stem) => stem.to_string_lossy().into_owned(),
            None => storage::display(&loaded.path),
        };
        let binding = Binding {
            path: loaded.path.clone(),
            base: loaded.base,
        };
        self.workspace
            .adopt(&loaded.document, name, Some(binding))
            .map_err(|error| error.message())?;
        let Some(twin) = twin else {
            return Ok("Document opened");
        };
        let here = storage::display(&loaded.path);
        self.build.lines.push(Line {
            level: Level::Warning,
            text: [
                "Two documents have the same identity: ",
                &twin,
                " and ",
                &here,
            ]
            .concat(),
            target: None,
        });
        Ok(TWIN)
    }
}
