//! Which classes the scripts of scene nodes stand for. Only the type a node
//! declares and the file it names are evidence: no script is ever read.

use super::{DOCUMENT, MOST_CLASSES, Mark, Row, TOO_MANY, linked};
use crate::studio::build::project::{LONGEST, class_name};
use crate::studio::welcome::document::{self, Class};
use builder::{Autoload, ScriptLink, ScriptUse};
use std::path::Path;
use visual::catalog::Catalog;
use visual::document::same_name;
use visual::semantic::{NativeSort, valid_identifier};

/// One class skeleton.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Made {
    pub name: String,
    /// The engine type of the nodes that use the script.
    pub base: String,
    pub script: String,
    pub uses: usize,
}

impl Made {
    pub(in crate::studio) fn class(&self) -> Class<'_> {
        Class {
            name: &self.name,
            base: &self.base,
            ready: false,
        }
    }
}

/// What one script use comes to, with the place of its class.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Verdict {
    Create(usize),
    Shared(usize),
    Manual(String),
}

/// The engine type the direct uses of one script agree on.
fn base_of<'a>(uses: &[&'a ScriptUse], catalog: Option<&Catalog>) -> Result<&'a str, String> {
    let told = |why: &str| Err(String::from(why));
    match uses.first().map(|held| &held.link) {
        Some(ScriptLink::File {
            path,
            script,
            present,
        }) => {
            if !path.starts_with("res://") {
                return told("the script is not identified by a file of the project");
            }
            if !present {
                return told("the script file is not in the project");
            }
            if !script {
                return told("the script property does not lead to a script file");
            }
        }
        _ => return told("the script is not an external file"),
    }
    let mut declared = uses.iter().filter(|held| !held.inherited).peekable();
    if declared.peek().is_none() {
        return told("the script only comes with an instanced scene");
    }
    let mut base: Option<&str> = None;
    for held in declared {
        let Some(class) = held.class.as_deref() else {
            return told("a node that uses it declares no type of its own");
        };
        if base.is_some_and(|base| base != class) {
            return told("its nodes have different types");
        }
        base = Some(class);
    }
    let Some(base) = base else {
        return told("no node declares its type");
    };
    let Some(catalog) = catalog else {
        return told("no compatible engine catalog is stored");
    };
    let native = catalog
        .owner(base)
        .is_some_and(|owner| matches!(owner.sort, NativeSort::Class));
    if !native || catalog.offer_class(base).is_none() {
        return Err(["the engine catalog does not offer the node type ", base].concat());
    }
    Ok(base)
}

/// A class name from the file of `script` that neither the engine, the
/// language nor an earlier class has.
fn free_name(script: &str, catalog: &Catalog, made: &[Made]) -> Option<String> {
    let file = script.rsplit('/').next()?;
    let plain = class_name(file.rsplit_once('.').map_or(file, |(stem, _)| stem));
    let taken = |name: &str| {
        let mut owners = catalog.owners().iter();
        name.eq_ignore_ascii_case("Self")
            || owners.any(|owner| owner.name.eq_ignore_ascii_case(name))
            || made.iter().any(|held| same_name(&held.name, name))
    };
    let numbered = (2_u32..).map(|number| {
        let suffix = number.to_string();
        let mut name = plain.clone();
        name.truncate(LONGEST.saturating_sub(suffix.len()));
        name.push_str(&suffix);
        name
    });
    // Each name can be taken once, so one of these is free.
    let tries = catalog.owners().len() + made.len() + 2;
    let mut names = std::iter::once(plain.clone()).chain(numbered).take(tries);
    names
        .find(|name| !taken(name))
        .filter(|name| valid_identifier(name))
}

/// The classes of `uses` and what each use comes to, in the order of script,
/// scene and node, which is also the order names are given in.
pub fn group<'a>(
    uses: &'a [ScriptUse],
    catalog: Option<&Catalog>,
) -> (Vec<Made>, Vec<(&'a ScriptUse, Verdict)>) {
    let mut sorted: Vec<&ScriptUse> = uses.iter().collect();
    sorted.sort_by(|first, second| {
        (linked(first), &first.scene, &first.node).cmp(&(
            linked(second),
            &second.scene,
            &second.node,
        ))
    });
    let mut made: Vec<Made> = Vec::new();
    let mut verdicts = Vec::with_capacity(sorted.len());
    for held in sorted.chunk_by(|first, second| first.link == second.link) {
        let script = held.first().map_or("", |first| linked(first));
        let class = base_of(held, catalog).and_then(|base| {
            let name = catalog.and_then(|catalog| free_name(script, catalog, &made));
            let name = name.ok_or("no class name can be made from the file name")?;
            Ok((name, base))
        });
        match class {
            Ok((name, base)) => {
                let at = made.len();
                let mut created = false;
                for found in held {
                    let verdict = if found.inherited || created {
                        Verdict::Shared(at)
                    } else {
                        created = true;
                        Verdict::Create(at)
                    };
                    verdicts.push((*found, verdict));
                }
                made.push(Made {
                    name,
                    base: base.to_owned(),
                    script: script.to_owned(),
                    uses: held.len(),
                });
            }
            Err(why) => {
                let manual = held
                    .iter()
                    .map(|found| (*found, Verdict::Manual(why.clone())));
                verdicts.extend(manual);
            }
        }
    }
    (made, verdicts)
}

/// Why the skeletons of `classes` cannot go into one document.
pub(super) fn refusal(classes: &[Made], catalog: Option<&Catalog>) -> Option<&'static str> {
    match catalog {
        _ if classes.len() > MOST_CLASSES => Some(TOO_MANY),
        Some(catalog) if !classes.is_empty() => {
            let wanted: Vec<Class<'_>> = classes.iter().map(Made::class).collect();
            document::build(Some(catalog), Path::new(DOCUMENT), &wanted).err()
        }
        _ => None,
    }
}

fn manual(why: &str) -> Mark {
    Mark::Manual(["Manual migration — ", why].concat())
}

/// One row for each script use.
pub(super) fn uses(made: &[Made], verdicts: &[(&ScriptUse, Verdict)]) -> Vec<Row> {
    let rows = verdicts.iter().map(|(found, verdict)| {
        let title = [&found.scene, " · node ", &found.node].concat();
        let host = found.class.as_deref();
        let inherited = if found.inherited {
            " · inherited from an instanced scene"
        } else {
            ""
        };
        let detail = [
            host.map_or("no type of its own", |held| held),
            " · script ",
            linked(found),
            inherited,
        ]
        .concat();
        let class = |at: &usize, label: &str| match made.get(*at) {
            Some(made) => Mark::Class([label, &made.name, " (", &made.base, ")"].concat()),
            None => manual("its class was not made"),
        };
        let mark = match verdict {
            Verdict::Create(at) => class(at, "Will create "),
            Verdict::Shared(at) => class(at, "Shared class "),
            Verdict::Manual(why) => manual(why),
        };
        Row::new("Script uses", title, detail, mark)
    });
    rows.collect()
}

/// An autoload scene shares the class of its root; nothing else of an autoload
/// has a node to verify a type with.
pub(super) fn autoload(held: &Autoload, made: &[Made], verdicts: &[(&ScriptUse, Verdict)]) -> Mark {
    let scene = Path::new(&held.path)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("tscn"));
    if !scene {
        return manual("an autoload without a scene has no node whose type can be verified");
    }
    let root = verdicts
        .iter()
        .find(|(found, _)| found.scene == held.path && found.node == ".");
    let class = match root {
        Some((_, Verdict::Create(at) | Verdict::Shared(at))) => made.get(*at),
        _ => None,
    };
    match class {
        Some(made) => Mark::Class(["Shared class ", &made.name, " (autoload scene)"].concat()),
        None => manual("no class is planned for the root of the autoload scene"),
    }
}
