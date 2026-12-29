//! The dialogues and items of a document, written as Rust where the game's own
//! library takes them in.

use crate::studio::Studio;
use std::io::Read;
use std::path::Path;

impl Studio {
    /// Write what the compiler makes of the dialogues and items of the document. A file
    /// that is not one of its own is never overwritten.
    pub(in crate::studio) fn write_content(&mut self, key: u64, path: &Path) {
        // A dialogue of the document may name rows that other documents declare.
        self.read_elsewhere();
        let rows = self.project_rows();
        let Some(document) = self.workspace.get(key) else {
            return;
        };
        let source = match compiler::content((document.authoring().symbols(), &rows)) {
            Ok(Some(source)) => source,
            Ok(None) => {
                self.status = "The document has nothing to write";
                return;
            }
            Err(why) => {
                self.status = why;
                return;
            }
        };
        if let Some(why) = foreign(path) {
            self.status = why;
            return;
        }
        self.status = match std::fs::write(path, source) {
            Ok(()) => "Game content written",
            Err(_) => "The game content could not be written there",
        };
    }
}

/// Why `path` cannot be written over: it holds something the compiler did not write.
fn foreign(path: &Path) -> Option<&'static str> {
    let Ok(file) = std::fs::File::open(path) else {
        return None;
    };
    if file.metadata().is_ok_and(|held| held.len() == 0) {
        return None;
    }
    let mut first = vec![0; compiler::WRITTEN.len()];
    let mut file = file;
    let same = file.read_exact(&mut first).is_ok() && first == compiler::WRITTEN.as_bytes();
    if same {
        None
    } else {
        Some("That file is not one the compiler wrote, so it was not replaced")
    }
}
