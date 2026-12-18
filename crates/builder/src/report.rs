//! What Cargo said about a build, reduced to what the editor needs.

use crate::json::{Json, parse};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Level {
    Error,
    Warning,
    Note,
}

/// A place in a generated file, as rustc reports it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Place {
    pub start: u32,
    pub end: u32,
    pub line: u32,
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
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub success: bool,
    /// The shared library the build produced, when it produced one.
    pub library: Option<PathBuf>,
    pub diagnostics: Vec<Diagnostic>,
}

/// The name of the crate the compiler generates.
const CRATE: &str = "frameworks_game";

fn level(name: &str) -> Level {
    match name {
        "error" | "error: internal compiler error" => Level::Error,
        "warning" => Level::Warning,
        _ => Level::Note,
    }
}

fn diagnostic(message: &Json) -> Option<Diagnostic> {
    let text = message.get("message")?.text()?;
    let named = message.get("level")?.text()?;
    let primary = message
        .get("spans")?
        .list()
        .iter()
        .find(|span| span.get("is_primary").and_then(Json::boolean) == Some(true));
    let place = primary.and_then(|span| {
        Some(Place {
            start: span.get("byte_start")?.index()?,
            end: span.get("byte_end")?.index()?,
            line: span.get("line_start")?.index()?,
        })
    });
    let file = primary.and_then(|span| span.get("file_name")?.text().map(String::from));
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
    })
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
                    self.library = Some(path);
                }
            }
            Some("compiler-message") => {
                if let Some(found) = message.get("message").and_then(diagnostic) {
                    self.diagnostics.push(found);
                }
            }
            Some("build-finished") => {
                self.success = message.get("success").and_then(Json::boolean) == Some(true);
            }
            _ => {}
        }
    }
}
