//! What Cargo said about a build, reduced to what the editor needs.

use crate::json::{Json, parse};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Level {
    Error,
    Warning,
    Note,
    Help,
}

/// A place in a generated file, as rustc reports it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Place {
    pub start: u32,
    pub end: u32,
    pub line: u32,
}

/// A span that is not the primary one: another place the message is about,
/// with the label rustc gives it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Located {
    pub file: String,
    pub place: Place,
    pub label: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    pub level: Level,
    pub code: Option<String>,
    pub message: String,
    pub rendered: String,
    /// The primary span, with the file it is in.
    pub file: Option<String>,
    pub place: Option<Place>,
    /// The other spans of the message.
    pub secondary: Vec<Located>,
    /// The notes and helps rustc attaches, with their own spans.
    pub children: Vec<Diagnostic>,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub success: bool,
    /// The shared library the build produced, when it produced one.
    pub library: Option<PathBuf>,
    pub diagnostics: Vec<Diagnostic>,
    /// Messages were too large or too many to keep, or two different
    /// libraries were reported: the report cannot prove a build.
    pub incomplete: bool,
}

/// The most diagnostics one report keeps.
const DIAGNOSTICS: usize = 500;
/// The most rendered diagnostic text one report keeps.
const TEXT: usize = 4 << 20;

/// The name of the crate the compiler generates.
const CRATE: &str = "frameworks_game";

fn level(name: &str) -> Level {
    match name {
        "error" | "error: internal compiler error" => Level::Error,
        "warning" => Level::Warning,
        "help" => Level::Help,
        _ => Level::Note,
    }
}

fn place_of(span: &Json) -> Option<Place> {
    Some(Place {
        start: span.get("byte_start")?.index()?,
        end: span.get("byte_end")?.index()?,
        line: span.get("line_start")?.index()?,
    })
}

fn diagnostic(message: &Json) -> Option<Diagnostic> {
    let text = message.get("message")?.text()?;
    let named = message.get("level")?.text()?;
    let spans = message.get("spans")?.list();
    let is_primary = |span: &&Json| span.get("is_primary").and_then(Json::boolean) == Some(true);
    let primary = spans.iter().find(is_primary);
    let place = primary.and_then(place_of);
    let file = primary.and_then(|span| span.get("file_name")?.text().map(String::from));
    let secondary = spans
        .iter()
        .filter(|span| !is_primary(span))
        .filter_map(|span| {
            Some(Located {
                file: String::from(span.get("file_name")?.text()?),
                place: place_of(span)?,
                label: span.get("label").and_then(Json::text).map(String::from),
            })
        })
        .collect();
    let children = match message.get("children") {
        Some(held) => held.list().iter().filter_map(diagnostic).collect(),
        None => Vec::new(),
    };
    let rendered = match message.get("rendered").and_then(Json::text) {
        Some(full) => full,
        None => text,
    };
    Some(Diagnostic {
        level: level(named),
        code: message
            .get("code")
            .and_then(|code| code.get("code")?.text().map(String::from)),
        message: String::from(text),
        rendered: String::from(rendered),
        file,
        place,
        secondary,
        children,
    })
}

/// The lint rustc puts the linker's own output under.
const LINKER_MESSAGES: &str = "linker_messages";
/// What Microsoft's linker names when it links a DLL.
const IMPORT_LIBRARY: &str = ".dll.lib";
const EXPORT_FILE: &str = ".dll.exp";
/// What every warning and error code of that linker starts with.
const LINKER_CODE: &str = "LNK";

/// Whether the linker only said which import library it wrote, which it says
/// for every DLL, in the language it speaks. Anything else it says is kept.
fn import_library_notice(found: &Diagnostic) -> bool {
    if found.code.as_deref() != Some(LINKER_MESSAGES) {
        return false;
    }
    let mut lines = found.message.lines().filter(|line| !line.trim().is_empty());
    let (Some(said), None) = (lines.next(), lines.next()) else {
        return false;
    };
    said.contains(IMPORT_LIBRARY) && said.contains(EXPORT_FILE) && !said.contains(LINKER_CODE)
}

fn library(artifact: &Json) -> Option<PathBuf> {
    let target = artifact.get("target")?;
    let kinds = target.get("kind")?.list();
    // Only the game crate's own library counts: a dependency that also
    // builds a shared library is not what Godot should load.
    if target.get("name")?.text() != Some(CRATE)
        || !kinds.iter().any(|kind| kind.text() == Some("cdylib"))
    {
        return None;
    }
    let shared = ["dll", "so", "dylib"];
    let names = artifact.get("filenames")?.list();
    let found = names.iter().filter_map(Json::text).find(|name| {
        shared
            .iter()
            .any(|extension| name.ends_with(&[".", extension].concat()))
    });
    found.map(PathBuf::from)
}

impl Report {
    /// Fold one line of Cargo's JSON stream into the report.
    pub fn line(&mut self, line: &str) {
        let Some(message) = parse(line) else {
            return;
        };
        match message.get("reason").and_then(Json::text) {
            Some("compiler-artifact") => {
                if let Some(path) = library(&message) {
                    self.incomplete |= self.library.as_ref().is_some_and(|held| *held != path);
                    self.library = Some(path);
                }
            }
            Some("compiler-message") => {
                let said = message.get("message").and_then(diagnostic);
                if let Some(found) = said.filter(|found| !import_library_notice(found)) {
                    let held: usize = self.diagnostics.iter().map(|d| d.rendered.len()).sum();
                    if self.diagnostics.len() < DIAGNOSTICS && held + found.rendered.len() <= TEXT {
                        self.diagnostics.push(found);
                    } else {
                        self.incomplete = true;
                    }
                }
            }
            Some("build-finished") => {
                self.success = message.get("success").and_then(Json::boolean) == Some(true);
            }
            _ => {}
        }
    }
}
