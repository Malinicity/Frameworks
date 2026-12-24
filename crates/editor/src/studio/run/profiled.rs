//! What the profiler calls each row, and the file it exports.

use crate::studio::Studio;
use crate::studio::build::Target;
use crate::studio::declare::full_name;
use std::io::Read;
use std::path::Path;

/// How every export begins, which tells one from a file of something else.
const HEADING: &[u8] = b"scope,site,entry,name,";

impl Studio {
    /// What `target` is called, with the graph it is in.
    pub(in crate::studio) fn recorded_name(&self, target: Option<Target>) -> String {
        let Some(target) = target else {
            return String::from("No node");
        };
        let found = match target {
            Target::Node { node, .. } => {
                let title = match self.node_title(target) {
                    Some(title) => String::from(title),
                    None => [
                        "Node ",
                        &node.number().to_string(),
                        " (removed or not open)",
                    ]
                    .concat(),
                };
                match self.graph_title(target) {
                    // An entry node is titled as its graph is.
                    Some(graph) if graph != title => Some([&title, " · ", graph].concat()),
                    _ => Some(title),
                }
            }
            Target::Graph {
                document, graph, ..
            } => {
                let mut open = self.workspace.documents().iter();
                let open = open.find(|held| held.id().number() == document);
                open.and_then(|held| held.authoring().name(graph))
                    .map(String::from)
            }
            Target::State { .. } | Target::Part { .. } => self.state_title(target),
            Target::Declaration { document, symbol }
            | Target::Beat {
                document, symbol, ..
            }
            | Target::Machine {
                document, symbol, ..
            } => {
                let mut open = self.workspace.documents().iter();
                let open = open.find(|held| held.id().number() == document);
                open.and_then(|held| full_name(held.authoring(), symbol))
            }
        };
        match found {
            Some(name) => name,
            None => String::from("Removed or not open"),
        }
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
        let text = profile.export(|site| self.recorded_name(self.run.sites.target_at(site)));
        self.status = match std::fs::write(path, text) {
            Ok(()) => "Profile exported",
            Err(_) => "The profile could not be written there",
        };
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
