//! State trees written as the Rust of the state tree runtime: the states are
//! numbers, choosing and ticking are a `match`, and the paths are constants.

use crate::dialogue::words::{action, upper};
use crate::emit::quoted;
use crate::origin::Part;
use crate::readable::Scalar;
use crate::written::Wrong;
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::SymbolId;
use visual::semantic::{
    Act, Check, Query, QueryGenerator, StateTree, Symbols, TagGroup, TreeTask, TreeValue, TreeWhen,
    Watch, WatchPart,
};

mod check;
mod code;
mod expand;
mod parts;
mod query;
mod record;
mod scopes;

use record::hash;

/// What the tasks of a tree may name in the document.
struct Named<'a> {
    talks: BTreeMap<SymbolId, &'a str>,
    queries: BTreeMap<SymbolId, (&'a str, &'a Query)>,
    /// The identity in its own document of what has another one here.
    authored: &'a BTreeMap<SymbolId, SymbolId>,
}

/// A line of the section and what it was written for.
#[derive(Clone, Debug)]
pub(crate) struct Mark {
    pub(crate) at: std::ops::Range<usize>,
    /// The tree, or the query, that says it.
    pub(crate) tree: SymbolId,
    pub(crate) what: Marked,
}

#[derive(Clone, Debug)]
pub(crate) enum Marked {
    /// The line that runs when the state at this place is entered.
    State {
        state: u16,
        name: Box<str>,
        /// What the frame holds there.
        reads: Vec<Read>,
    },
    /// A line of a rule, a task or a query test.
    Part(Part),
}

/// A variable a debugger reads where a state is entered.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Read {
    /// Its identity in the tree of the state.
    pub(crate) identity: u32,
    /// Its place in the written tree, which names the local.
    pub(crate) board: u16,
    pub(crate) scalar: Scalar,
}

/// Marks of a text that was put after `before` bytes of another.
fn after(before: usize, marks: Vec<Mark>) -> impl Iterator<Item = Mark> {
    marks.into_iter().map(move |mut mark| {
        mark.at = mark.at.start + before..mark.at.end + before;
        mark
    })
}

/// The text of a section and the lines of it where states are entered.
pub(crate) struct Section {
    pub(crate) text: String,
    pub(crate) marks: Vec<Mark>,
}

/// The section of every state tree and query the symbols hold, or `None` when
/// they hold none.
pub(crate) fn states(
    symbols: &Symbols,
    authored: &BTreeMap<SymbolId, SymbolId>,
) -> Result<Option<Section>, &'static str> {
    if symbols
        .contents
        .iter()
        .any(|held| crate::bound::waits(&held.what))
    {
        return Err("A query or a state tree reads a table cell that was not read.");
    }
    let trees: Vec<(SymbolId, &str, &StateTree)> = symbols
        .contents
        .iter()
        .filter_map(|held| Some((held.id, &*held.name, held.state_tree()?)))
        .collect();
    let written: BTreeMap<SymbolId, &StateTree> =
        trees.iter().map(|(id, _, tree)| (*id, *tree)).collect();
    let contents = symbols.contents.iter();
    let named = Named {
        authored,
        talks: contents
            .clone()
            .filter_map(|held| held.dialogue().map(|_| (held.id, &*held.name)))
            .collect(),
        queries: contents
            .filter_map(|held| Some((held.id, (&*held.name, held.query()?))))
            .collect(),
    };
    if trees.is_empty() && named.queries.is_empty() {
        return Ok(None);
    }
    let local = crate::host::local_rows(symbols);
    let mut modules = BTreeSet::new();
    let mut tags = BTreeSet::new();
    let mut out = String::new();
    let mut marks = Vec::new();
    let mut listed = Vec::new();
    for (id, name, _) in &trees {
        let module = ["tree_", &upper(name).to_ascii_lowercase()].concat();
        if !modules.insert(module.clone()) {
            return Err("Two state trees have names that compile to the same identifier.");
        }
        let expanded = expand::expand(*id, &written)?;
        let tree = &expanded.tree;
        if !check::settles(tree) {
            return Err("Rules that fire at once go round without ever stopping.");
        }
        check::writes(tree)?;
        check::choices(tree)?;
        check::watches(tree)?;
        check::distances(tree)?;
        let words = Words::of(tree);
        tags.extend(words.tags.iter().map(|tag| String::from(*tag)));
        let duties = duties(tree, &named, local.as_deref())?;
        let (written, held) = code::tree(&module, name, &expanded, &words, &named, &duties);
        marks.extend(after(out.len(), held));
        out.push_str(&written);
        listed.push(["&", &module, "::Tree"].concat());
    }
    out.push_str("/// Every state tree of the game.\n");
    out.push_str(
        &[
            "pub static TREES: &[&dyn states_core::TreeCode] = &[",
            &listed.join(", "),
            "];\n",
        ]
        .concat(),
    );
    let (written, held) = queried(&named, &mut modules)?;
    marks.extend(after(out.len(), held));
    out.push_str(&written);
    out.push_str(&declared(&tags));
    Ok(Some(Section { text: out, marks }))
}

/// A draft that still points at what was removed is refused at the state.
pub(crate) fn broken(symbols: &Symbols) -> Result<(), Wrong> {
    for content in &symbols.contents {
        let states = content.state_tree().map(|tree| &tree.states);
        for (at, state) in states.into_iter().flatten().enumerate() {
            let why = if state.lost_target() {
                "A rule goes to a state that was removed."
            } else if state.lost_variable() {
                "A state uses a variable that was removed."
            } else if let Some(why) = scopes::refused(symbols, state) {
                why
            } else {
                continue;
            };
            return Err(Wrong::state(why, content.id, at));
        }
    }
    Ok(())
}

/// Whether a tree reaches beyond the gameplay world: only a game installed with
/// its tables can answer it.
pub(crate) fn tied(symbols: &Symbols) -> bool {
    let trees = || symbols.contents.iter().filter_map(|held| held.state_tree());
    // Which ability a number names is known to the installed game.
    let mut variables = trees().flat_map(|tree| &tree.variables);
    if variables.any(|held| matches!(held.start, TreeValue::Ready(_))) {
        return true;
    }
    let mut states = trees().flat_map(|tree| &tree.states);
    states.any(|state| {
        let asks = matches!(state.asks, Check::Item { .. } | Check::Quest { .. });
        let does = |task: &TreeTask| {
            matches!(
                task,
                TreeTask::Do(_) | TreeTask::Talk(_) | TreeTask::Aim { .. }
            )
        };
        asks || !state.effects.is_empty() || state.tasks.iter().any(does)
    })
}

/// What a task asks another system to do, as the Rust that says it.
pub(crate) struct Duty {
    pub(crate) state: usize,
    pub(crate) slot: usize,
    pub(crate) said: String,
}

/// A quest event of an installed game that names a row of its table, counted from
/// `Act::FIRST_EVENT`, is the key the journal hears, as a dialogue says it.
fn done(act: &Act, local: Option<&[bool]>) -> Result<String, &'static str> {
    let (Act::QuestEvent(raw), Some(local)) = (act, local) else {
        if matches!(act, Act::Count(_)) {
            return Err("A state cannot count a number of a dialogue.");
        }
        if matches!(act, Act::SetNumber { .. } | Act::AddNumber { .. }) {
            return Err("A state cannot change a number of a dialogue.");
        }
        return Ok(["Some(Duty::Act(", &action(act), "))"].concat());
    };
    let row = raw
        .number()
        .and_then(|raw| raw.checked_sub(Act::FIRST_EVENT))
        .and_then(|row| usize::try_from(row).ok())
        .filter(|row| local.get(*row) == Some(&true))
        .ok_or("A state can make an event happen only if its row has no tag; send the tag of one that has it.")?;
    Ok([
        "super::LOCAL_EVENT_",
        &row.to_string(),
        ".map(|key| Duty::Act(Action::QuestEvent(key.0)))",
    ]
    .concat())
}

/// Where a watch keeps what it sees, as the Rust that says it.
fn sight(watch: &Watch) -> String {
    let parts = ["into", "seen", "distance", "unseen"]
        .into_iter()
        .zip(WatchPart::ALL);
    let kept: Vec<String> = parts
        .map(|(word, part)| {
            let held = watch.held(part).map_or_else(
                || String::from("None"),
                |at| ["Some(", &at.to_string(), ")"].concat(),
            );
            [word, ": ", &held].concat()
        })
        .collect();
    ["Sight { ", &kept.join(", "), " }"].concat()
}

/// An actor variable takes the target the best point was made around, which
/// only a query that makes its points around its targets has.
fn keeps(tree: &StateTree, query: &Query, into: Option<u16>) -> Result<(), &'static str> {
    let held = into.and_then(|into| tree.variables.get(usize::from(into)));
    let actor = held.is_some_and(|held| held.start == TreeValue::Actor);
    if actor && !matches!(query.generator, QueryGenerator::Around { .. }) {
        return Err(
            "A state keeps the actor of a query that does not make its points around its targets.",
        );
    }
    Ok(())
}

fn duties(
    tree: &StateTree,
    named: &Named<'_>,
    local: Option<&[bool]>,
) -> Result<Vec<Duty>, &'static str> {
    let mut out = Vec::new();
    for (state, held) in tree.states.iter().enumerate() {
        for (slot, task) in held.tasks.iter().enumerate() {
            let said = match task {
                TreeTask::Do(act) => done(act, local)?,
                TreeTask::Talk(id) => {
                    let id = id.ok_or("A state runs a dialogue that is not chosen.")?;
                    let name = named
                        .talks
                        .get(&id)
                        .ok_or("A state runs a dialogue that is not in the document.")?;
                    ["Some(Duty::Talk(", &quoted(name), "))"].concat()
                }
                TreeTask::Query(id, into) => {
                    let id = id.ok_or("A state runs a query that is not chosen.")?;
                    let (name, query) = named
                        .queries
                        .get(&id)
                        .ok_or("A state runs a query that is not in the document.")?;
                    keeps(tree, query, *into)?;
                    let into = into.map_or_else(
                        || String::from("None"),
                        |into| ["Some(", &into.to_string(), ")"].concat(),
                    );
                    ["Some(Duty::Query(", &quoted(name), ", ", &into, "))"].concat()
                }
                TreeTask::Watch(watch) => {
                    let id = watch.query;
                    let id = id.ok_or("A state runs a query that is not chosen.")?;
                    let (name, query) = named
                        .queries
                        .get(&id)
                        .ok_or("A state runs a query that is not in the document.")?;
                    keeps(tree, query, watch.into)?;
                    [
                        "Some(Duty::Watch(",
                        &quoted(name),
                        ", ",
                        &sight(watch),
                        "))",
                    ]
                    .concat()
                }
                TreeTask::Aim {
                    ability,
                    event,
                    target,
                } => [
                    "Some(Duty::Aim { ability: ",
                    &ability.to_string(),
                    ", event: ",
                    &event.to_string(),
                    ", target: ",
                    &target.to_string(),
                    " })",
                ]
                .concat(),
                TreeTask::Wait(_)
                | TreeTask::WaitFor(_)
                | TreeTask::WaitAbout(..)
                | TreeTask::Game(_)
                | TreeTask::Write { .. } => continue,
            };
            out.push(Duty { state, slot, said });
        }
    }
    Ok(out)
}

/// Every query as a module of its own, and the list of them, which the
/// library installs beside the trees even when there is none.
fn queried(
    named: &Named<'_>,
    modules: &mut BTreeSet<String>,
) -> Result<(String, Vec<Mark>), &'static str> {
    let mut out = String::from("\n");
    let mut listed = Vec::new();
    let mut marks = Vec::new();
    for (id, (name, held)) in &named.queries {
        let module = ["query_", &upper(name).to_ascii_lowercase()].concat();
        if !modules.insert(module.clone()) {
            return Err("Two queries have names that compile to the same identifier.");
        }
        let (written, lines) = query::query(&module, *id, name, held);
        marks.extend(after(out.len(), lines));
        out.push_str(&written);
        listed.push(["&", &module, "::Query"].concat());
    }
    out.push_str("/// Every query of the game.\n");
    out.push_str("pub static QUERIES: &[&dyn states_core::query::QueryCode] = &[");
    out.push_str(&listed.join(", "));
    out.push_str("];\n");
    Ok((out, marks))
}

/// Declare the tags the trees name, beside the ones of the rules.
fn declared(tags: &BTreeSet<String>) -> String {
    let mut out = String::from(
        "\npub fn state_tags(declarations: &mut gas_core::tags::TagDeclarations) -> Option<()> {\n",
    );
    for tag in tags {
        out.push_str(
            &[
                "    match declarations.add(",
                &quoted(tag),
                ") {\n        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}\n        Err(_) => return None,\n    }\n",
            ]
            .concat(),
        );
    }
    if tags.is_empty() {
        out.push_str("    let _ = declarations;\n");
    }
    out.push_str("    Some(())\n}\n");
    out
}

/// What one tree names, each in the order its number counts.
pub(crate) struct Words<'a> {
    pub(crate) tags: Vec<&'a str>,
    pub(crate) events: Vec<&'a str>,
    pub(crate) tasks: Vec<&'a str>,
}

fn place<'a>(list: &mut Vec<&'a str>, word: &'a str) {
    if !list.contains(&word) {
        list.push(word);
    }
}

fn grouped<'a>(list: &mut Vec<&'a str>, groups: &'a [TagGroup]) {
    for group in groups {
        group.tags.iter().for_each(|tag| place(list, tag));
        grouped(list, &group.groups);
    }
}

impl<'a> Words<'a> {
    fn of(tree: &'a StateTree) -> Self {
        let mut words = Self {
            tags: Vec::new(),
            events: Vec::new(),
            tasks: Vec::new(),
        };
        for state in &tree.states {
            for tag in &state.requires {
                place(&mut words.tags, tag);
            }
            grouped(&mut words.tags, &state.groups);
            for tag in &state.tags {
                place(&mut words.tags, tag);
            }
            for task in &state.tasks {
                if let TreeTask::Game(game) = task {
                    place(&mut words.tasks, &game.name);
                }
            }
            for rule in &state.rules {
                if let TreeWhen::Event(name) = &rule.when {
                    place(&mut words.events, name);
                }
            }
        }
        words
    }

    pub(crate) fn number(list: &[&str], word: &str) -> usize {
        list.iter().take_while(|held| **held != word).count()
    }
}
