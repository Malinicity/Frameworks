//! Which scenes are made of a scene, and which of them name one of its nodes: an override or a
//! child written under it, a connection to it, or a path to it. Taking such a node out of its
//! scene, or calling it otherwise, would leave that file pointing nowhere.

use super::{File, Of, Scenes};
use std::collections::BTreeSet;

const PATH: &str = "NodePath(\"";

/// `path` below the node at `holder`.
fn joined(holder: &str, path: &str) -> String {
    match (holder, path) {
        (".", _) => path.to_owned(),
        (_, ".") => holder.to_owned(),
        _ => [holder, "/", path].concat(),
    }
}

/// Whether `path` is the node at `whole` or one under it.
fn under(path: &str, whole: &str) -> bool {
    path.strip_prefix(whole)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Whether the path written at the node `base` leads to `whole` or under it. A step above the
/// root stays at the root, as the start of a resource's paths is not known.
fn leads(base: &str, written: &str, whole: &str) -> bool {
    let written = written.split(':').next().map_or("", |held| held);
    if written.is_empty() || written.starts_with('/') {
        return false;
    }
    let last = whole.rsplit('/').next().map_or(whole, |held| held);
    let mut at: Vec<&str> = base.split('/').filter(|part| *part != ".").collect();
    for part in written.split('/') {
        match part {
            "." => {}
            ".." => {
                at.pop();
            }
            _ if part.strip_prefix('%') == Some(last) => return true,
            _ => at.push(part),
        }
    }
    under(&at.join("/"), whole)
}

/// Whether anything written in `file` names the node at `whole`, or one under it.
fn names(file: &File, whole: &str) -> bool {
    let text = &file.text;
    text.sections.iter().enumerate().any(|(at, section)| {
        let node = file.nodes.iter().find(|node| node.section == at);
        if node.is_some_and(|node| under(&node.path, whole)) {
            return true;
        }
        let ends: &[&str] = match text.tag(section) {
            "connection" => &["from", "to"],
            "editable" => &["path"],
            _ => &[],
        };
        let mut ends = ends.iter().filter_map(|key| text.named(section, key));
        if ends.any(|end| under(&end, whole)) {
            return true;
        }
        let base = node.map_or(".", |node| node.path.as_str());
        let values = section.entries.iter().chain(&section.attributes);
        let mut values = values.map(|entry| text.at(&entry.value));
        values.any(|value| {
            let written = value.split(PATH).skip(1);
            let mut written = written.filter_map(|rest| rest.split('"').next());
            written.any(|path| leads(base, path, whole))
        })
    })
}

/// The nodes of `file` that are the root of the scene at `place`.
fn holders<'f>(file: &'f File, place: &'f str) -> impl Iterator<Item = &'f str> {
    let held = file.nodes.iter();
    let held = held.filter(move |node| matches!(&node.of, Of::Scene(of) if of == place));
    held.map(|node| node.path.as_str())
}

impl Scenes {
    /// Whether the scene at `whole` is the one at `part`, or has it somewhere in what it is
    /// made of.
    pub(crate) fn made_of(&self, whole: &str, part: &str) -> bool {
        let mut waiting = vec![whole.to_owned()];
        let mut seen = BTreeSet::new();
        while let Some(place) = waiting.pop() {
            if place == part {
                return true;
            }
            if !seen.insert(place.clone()) {
                continue;
            }
            let nodes = self.file(&place).map(|file| file.nodes.iter());
            waiting.extend(nodes.into_iter().flatten().filter_map(|node| {
                let Of::Scene(inner) = &node.of else {
                    return None;
                };
                Some(inner.clone())
            }));
        }
        false
    }

    /// The other scenes that are made of the one at `scene`.
    pub(crate) fn holding(&self, scene: &str) -> Vec<String> {
        let others = self.files.iter().filter(|file| file.place != scene);
        let holding = others.filter(|file| self.made_of(&file.place, scene));
        holding.map(|file| file.place.clone()).collect()
    }

    /// The first scene that names the node at `node` of `scene`, or one under it, from outside.
    pub(crate) fn named_elsewhere(&self, scene: &str, node: &str) -> Option<String> {
        if node == "." {
            return None;
        }
        let mut waiting = vec![(scene.to_owned(), node.to_owned())];
        let mut seen = BTreeSet::new();
        while let Some((place, path)) = waiting.pop() {
            for file in &self.files {
                for holder in holders(file, &place) {
                    let whole = joined(holder, &path);
                    if names(file, &whole) {
                        return Some(file.place.clone());
                    }
                    let next = (file.place.clone(), whole);
                    if seen.insert(next.clone()) && seen.len() < 4096 {
                        waiting.push(next);
                    }
                }
            }
        }
        None
    }
}
