//! What rustc and Cargo said, as lines that lead to the nodes they are about.

use super::target::target_of;
use super::{Line, Target};
use builder::{Diagnostic, Level, Located, Place};
use compiler::{Generated, Origin};

/// A place in generated text.
type At<'d> = Option<(&'d str, u32)>;

/// Where a line leads, where it is about, and what it says.
type Said = (Option<Target>, Option<(String, u32)>, String);

struct Lines<'g> {
    generated: &'g Generated,
    lines: Vec<Line>,
    /// What has been said, so that nothing is said twice.
    seen: Vec<Said>,
}

impl Lines<'_> {
    fn add(&mut self, level: Level, text: String, target: Option<Target>, at: At<'_>) {
        let at = at.map(|(file, start)| (file.replace('\\', "/"), start));
        let key = (target, at, text);
        if self.seen.contains(&key) {
            return;
        }
        self.lines.push(Line {
            level,
            text: key.2.clone(),
            target,
        });
        self.seen.push(key);
    }

    fn origin(&self, at: At<'_>) -> Option<&Origin> {
        let (file, start) = at?;
        self.generated.origin_at(file, start)
    }

    /// The uses of macros and collapsed graphs the node at a place was
    /// expanded through, outermost first: each is another node to go to.
    fn uses(&mut self, level: Level, at: At<'_>) {
        let Some(Origin::Node {
            document, through, ..
        }) = self.origin(at)
        else {
            return;
        };
        let targets: Vec<Target> = through
            .iter()
            .map(|step| Target::Node {
                document: *document,
                graph: step.graph,
                node: step.node,
            })
            .collect();
        for target in targets {
            self.add(
                level,
                String::from("in this use of the macro"),
                Some(target),
                at,
            );
        }
    }

    /// One message rustc attaches to another, or one more place it is about.
    /// `said` is what was already printed: a message it holds is not repeated.
    fn child(&mut self, said: &str, child: &Diagnostic) {
        let at = child
            .file
            .as_deref()
            .zip(child.place.map(|held| held.start));
        let target = self.origin(at).and_then(target_of);
        let printed = said.contains(child.message.as_str());
        match (target, child.place) {
            (Some(target), Some(place)) => {
                let text = if printed {
                    position(child.file.as_deref(), place)
                } else {
                    child.message.clone()
                };
                self.add(child.level, text, Some(target), at);
            }
            _ if printed => {}
            _ => self.add(child.level, child.message.clone(), None, at),
        }
        self.uses(child.level, at);
        for held in &child.secondary {
            self.secondary(child.level, held);
        }
        for held in &child.children {
            self.child(said, held);
        }
    }

    fn secondary(&mut self, level: Level, held: &Located) {
        let at = Some((held.file.as_str(), held.place.start));
        // A place no node produced has nothing to lead to, and the rendered
        // message already shows it.
        let Some(target) = self.origin(at).and_then(target_of) else {
            return;
        };
        let text = match &held.label {
            Some(label) => label.clone(),
            None => position(Some(&held.file), held.place),
        };
        self.add(level, text, Some(target), at);
        self.uses(level, at);
    }

    fn root(&mut self, item: &Diagnostic) {
        let at = item.file.as_deref().zip(item.place.map(|held| held.start));
        let target = self.origin(at).and_then(target_of);
        let said = item.rendered.trim_end().to_owned();
        self.add(item.level, said.clone(), target, at);
        self.uses(item.level, at);
        for held in &item.secondary {
            self.secondary(Level::Note, held);
        }
        for held in &item.children {
            self.child(&said, held);
        }
    }
}

fn position(file: Option<&str>, place: Place) -> String {
    let line = place.line.to_string();
    match file {
        Some(file) => [file, ":", &line].concat(),
        None => ["generated source:", &line].concat(),
    }
}

/// The lines of `diagnostics`, in the order rustc gave them.
pub(super) fn lines<'d>(
    generated: &Generated,
    diagnostics: impl Iterator<Item = &'d Diagnostic>,
) -> Vec<Line> {
    let mut held = Lines {
        generated,
        lines: Vec::new(),
        seen: Vec::new(),
    };
    for item in diagnostics {
        held.root(item);
    }
    held.lines
}

/// What Cargo itself wrote that the messages do not already say: not its
/// progress, and not the count of the errors it lists above.
fn further(stderr: &str) -> String {
    let progress = [
        "Compiling ",
        "Checking ",
        "Finished ",
        "Fresh ",
        "Locking ",
        "Adding ",
        "Updating ",
        "Running ",
        "Blocking ",
        "error: could not compile ",
        "warning: build failed",
    ];
    let kept = stderr.lines().filter(|line| {
        let line = line.trim_start();
        let summary = line.starts_with("warning: ") && line.contains(" generated ");
        !line.is_empty() && !summary && !progress.iter().any(|head| line.starts_with(head))
    });
    kept.collect::<Vec<_>>().join("\n")
}

/// A build that failed: what rustc said, then whatever else Cargo did. A
/// note or a help is left out only when there is an error or a warning to
/// read instead.
pub(super) fn failure(
    generated: &Generated,
    diagnostics: &[Diagnostic],
    stderr: &str,
) -> Vec<Line> {
    let grave = |item: &&Diagnostic| matches!(item.level, Level::Error | Level::Warning);
    let any = diagnostics.iter().any(|item| grave(&item));
    let mut held = lines(
        generated,
        diagnostics.iter().filter(|item| !any || grave(item)),
    );
    let further = if held.is_empty() {
        stderr.trim_end().to_owned()
    } else {
        further(stderr)
    };
    if !further.is_empty() || held.is_empty() {
        held.push(Line {
            level: Level::Error,
            text: further,
            target: None,
        });
    }
    held
}

#[cfg(test)]
mod tests;
