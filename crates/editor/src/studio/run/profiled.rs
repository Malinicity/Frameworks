//! What the debugger calls a node, a graph or a declaration with the document
//! it is of, and the file the profiler exports.

use super::Scope;
use super::values::state_said;
use crate::studio::Studio;
use crate::studio::build::Target;
use crate::studio::declare::full_name;
use std::io::Read;
use std::path::Path;
use visual::authoring::Authoring;

/// How every export begins, which tells one from a file of something else.
const HEADING: &[u8] = b"scope,site,entry,name,";

impl Studio {
    /// The name and the contents of the document numbered `document`: the
    /// open one as it is now, else what the running build read of it.
    pub(in crate::studio) fn known_document(&self, document: u128) -> Option<(&str, &Authoring)> {
        let mut open = self.workspace.documents().iter();
        match open.find(|held| held.id().number() == document) {
            Some(held) => Some((held.name(), held.authoring())),
            None => self.run.documents.find(document),
        }
    }

    /// What `target` is called, with the graph and the document it is in. One
    /// that was deleted since the build is called as the build had it.
    pub(in crate::studio) fn recorded_name(&self, target: Option<Target>) -> String {
        let Some(target) = target else {
            return String::from("No node");
        };
        let number = target.document();
        let Some((document, authoring)) = self.known_document(number) else {
            return String::from("Removed");
        };
        if let Some(name) = held_name(authoring, target) {
            return [&name, " · ", document].concat();
        }
        let built = self.run.documents.find(number);
        let name = match built.and_then(|(_, then)| held_name(then, target)) {
            Some(name) => name,
            None => match target {
                Target::Node { node, .. } => ["Node ", &node.number().to_string()].concat(),
                _ => return ["Removed · ", document].concat(),
            },
        };
        [&name, " · ", document, " · removed"].concat()
    }

    /// Write the profile of the last run to `path`, over an export but over no
    /// other file.
    pub(in crate::studio) fn write_profile(&mut self, path: &Path) {
        let Some(profile) = &self.run.traced.profile else {
            self.status = "No costs have been recorded";
            return;
        };
        if foreign(path) {
            self.status = "That file is not a profile export, so it was not replaced";
            return;
        }
        let mut text = profile.export(|site| self.recorded_name(self.run.sites.target_at(site)));
        let rows = self.run.traced.rows(Scope::Classes).iter();
        let rows = rows.filter_map(|row| {
            let (class, document) = row.class.as_ref()?;
            Some((self.class_name(class, *document), &row.cost))
        });
        text.push_str(&debugger::export_rows("class", rows));
        self.status = match std::fs::write(path, text) {
            Ok(()) => "Profile exported",
            Err(_) => "The profile could not be written there",
        };
    }
}

/// What `authoring` calls `target`, when it still holds it.
fn held_name(authoring: &Authoring, target: Target) -> Option<String> {
    match target {
        Target::Node { graph, node, .. } => {
            let title = authoring.session(graph)?.graph().node(node)?.title();
            Some(match authoring.name(graph) {
                // An entry node is titled as its graph is.
                Some(graph) if graph != title => [title, " · ", graph].concat(),
                _ => String::from(title),
            })
        }
        Target::Graph { graph, .. } => authoring.name(graph).map(String::from),
        Target::State { .. } | Target::Part { .. } => state_said(authoring, target),
        Target::Declaration { symbol, .. }
        | Target::Beat { symbol, .. }
        | Target::Machine { symbol, .. } => full_name(authoring, symbol),
    }
}

/// Whether `path` holds something that is not an export.
fn foreign(path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    if file.metadata().is_ok_and(|held| held.len() == 0) {
        return false;
    }
    let mut first = [0; HEADING.len()];
    file.read_exact(&mut first).is_err() || first != HEADING
}
