//! What the file chooser was opened for, and which files that takes.

use crate::storage::EXTENSION;
use crate::storage::manifest::PROJECT_EXTENSION;
use crate::studio::files::After;
use std::path::Path;

/// The file that makes a folder an engine project.
const ENGINE_PROJECT: &str = "project.godot";

/// What programs of spreadsheets call the text they export.
const SHEETS: [&str; 3] = ["csv", "tsv", "txt"];

pub(in crate::studio::files) fn engine_project(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(ENGINE_PROJECT))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Purpose {
    Open,
    /// Another version of this document, to compare with it.
    Compare {
        key: u64,
    },
    /// The file of the project to open.
    Manifest,
    /// The folder to open as it is.
    Folder,
    /// The engine project to bring in.
    Import,
    /// A media file of the disk to bring into the project.
    ImportFile,
    /// Where a new project is made.
    Parent,
    /// The project file that stands for one that was not found.
    Locate,
    /// A spreadsheet with the rows of this table.
    Rows {
        key: u64,
        table: visual::graph::SymbolId,
    },
    Save {
        key: u64,
        after: After,
    },
    SaveTemplate,
    InsertTemplate,
    /// Where the compiler writes the dialogues of this document.
    Content {
        key: u64,
    },
    /// Where the profile of the last run is written.
    Profile,
    /// Where a copy of this document is written; its tab stays on its file.
    Copy {
        key: u64,
    },
    /// The folder the last generated crate is copied to.
    Source {
        stale: bool,
    },
    /// Where a report of an issue is drafted.
    Report,
}

impl Purpose {
    /// The extensions of the files that are listed and taken. A folder is asked
    /// for with none.
    pub(super) const fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Folder | Self::Import | Self::Parent | Self::Source { .. } => &[],
            Self::Manifest | Self::Locate => &[PROJECT_EXTENSION],
            Self::Rows { .. } => &SHEETS,
            Self::ImportFile => &builder::MEDIA,
            Self::Content { .. } => &["rs"],
            Self::Profile => &["csv"],
            Self::Report => &["md"],
            Self::Open
            | Self::Compare { .. }
            | Self::Save { .. }
            | Self::Copy { .. }
            | Self::SaveTemplate
            | Self::InsertTemplate => &[EXTENSION],
        }
    }

    /// Whether what is named is written, and so must be a name that can be made.
    pub(super) const fn writes(self) -> bool {
        matches!(
            self,
            Self::Content { .. }
                | Self::Profile
                | Self::Save { .. }
                | Self::Copy { .. }
                | Self::Report
                | Self::SaveTemplate
        )
    }

    /// Whether the file at `path` is listed and taken. A project is also opened
    /// from its engine project file, which stands for a folder that may have no
    /// project file of its own.
    pub(super) fn takes(self, path: &Path) -> bool {
        let known = path.extension().is_some_and(|value| {
            let mut wanted = self.extensions().iter();
            wanted.any(|known| value.eq_ignore_ascii_case(known))
        });
        known || (self == Self::Manifest && engine_project(path))
    }
}
