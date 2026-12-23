//! State trees written as the Rust of the state tree runtime: the states are
//! numbers, choosing and ticking are a `match`, and the paths are constants.

use crate::dialogue::words::{action, upper};
use crate::emit::quoted;
use crate::fnv::Fnv;
use crate::written::Wrong;
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::SymbolId;
use visual::semantic::{
    Act, Check, Query, RulePriority, StateTree, Symbols, TagAsk, TreePick, TreeRule, TreeState,
    TreeTask, TreeValue, TreeWhen,
};

mod check;
mod code;
mod expand;
mod query;

/// What the tasks of a tree may name in the document.
struct Named<'a> {
    talks: BTreeMap<SymbolId, &'a str>,
    queries: BTreeMap<SymbolId, (&'a str, &'a Query)>,
}

/// A line of the section that runs when a state of a tree is entered.
#[derive(Clone, Debug)]
pub(crate) struct Mark {
    pub(crate) at: std::ops::Range<usize>,
    pub(crate) tree: SymbolId,
    pub(crate) state: u16,
    pub(crate) name: Box<str>,
}

/// The text of a section and the lines of it where states are entered.
pub(crate) struct Section {
    pub(crate) text: String,
    pub(crate) marks: Vec<Mark>,
}

/// The section of every state tree and query the symbols hold, or `None` when
/// they hold none.
pub(crate) fn states(symbols: &Symbols) -> Result<Option<Section>, &'static str> {
    let trees: Vec<(SymbolId, &str, &StateTree)> = symbols
        .contents
        .iter()
        .filter_map(|held| Some((held.id, &*held.name, held.state_tree()?)))
        .collect();
    let written: BTreeMap<SymbolId, &StateTree> =
        trees.iter().map(|(id, _, tree)| (*id, *tree)).collect();
    let contents = symbols.contents.iter();
    let named = Named {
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
        let words = Words::of(tree);
        tags.extend(words.tags.iter().map(|tag| String::from(*tag)));
        let duties = duties(tree, &named, local.as_deref())?;
        let (written, held) = code::tree(&module, name, &expanded, &words, &named, &duties);
        marks.extend(held.into_iter().map(|mut mark| {
            mark.at = mark.at.start + out.len()..mark.at.end + out.len();
            mark
        }));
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
    out.push_str(&queried(&named, &mut modules)?);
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
        asks || state.tasks.iter().any(does)
    })
}

/// What a task asks another system to do, as the Rust that says it.
pub(crate) struct Duty {
    pub(crate) state: usize,
    pub(crate) slot: usize,
    pub(crate) said: String,
}

/// A quest event of an installed game that names a row of its table, written as
/// 100 and the row, is the key the journal hears, as a dialogue says it.
fn done(act: Act, local: Option<&[bool]>) -> Result<String, &'static str> {
    let (Act::QuestEvent(raw), Some(local)) = (act, local) else {
        if matches!(act, Act::Count(_)) {
            return Err("A state cannot count a number of a dialogue.");
        }
        return Ok(["Some(Duty::Act(", &action(act), "))"].concat());
    };
    let row = usize::try_from(raw)
        .ok()
        .and_then(|raw| raw.checked_sub(100))
        .filter(|row| local.get(*row) == Some(&true))
        .ok_or("A state happens an event that is not an event of the document without a tag.")?;
    Ok([
        "super::LOCAL_EVENT_",
        &row.to_string(),
        ".map(|key| Duty::Act(Action::QuestEvent(key.0)))",
    ]
    .concat())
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
                TreeTask::Do(act) => done(*act, local)?,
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
                    let (name, _) = named
                        .queries
                        .get(&id)
                        .ok_or("A state runs a query that is not in the document.")?;
                    let into = into.map_or_else(
                        || String::from("None"),
                        |into| ["Some(", &into.to_string(), ")"].concat(),
                    );
                    ["Some(Duty::Query(", &quoted(name), ", ", &into, "))"].concat()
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
                TreeTask::Wait(_) | TreeTask::Game(_) | TreeTask::Write { .. } => continue,
            };
            out.push(Duty { state, slot, said });
        }
    }
    Ok(out)
}

/// Every query as a module of its own, and the list of them, which the
/// library installs beside the trees even when there is none.
fn queried(named: &Named<'_>, modules: &mut BTreeSet<String>) -> Result<String, &'static str> {
    let mut out = String::from("\n");
    let mut listed = Vec::new();
    for (name, held) in named.queries.values() {
        let module = ["query_", &upper(name).to_ascii_lowercase()].concat();
        if !modules.insert(module.clone()) {
            return Err("Two queries have names that compile to the same identifier.");
        }
        out.push_str(&query::query(&module, name, held));
        listed.push(["&", &module, "::Query"].concat());
    }
    out.push_str("/// Every query of the game.\n");
    out.push_str("pub static QUERIES: &[&dyn states_core::query::QueryCode] = &[");
    out.push_str(&listed.join(", "));
    out.push_str("];\n");
    Ok(out)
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
            for tag in &state.tags {
                place(&mut words.tags, tag);
            }
            for task in &state.tasks {
                if let TreeTask::Game(name) = task {
                    place(&mut words.tasks, name);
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

/// The tags a state asks for; one asked for all of them hashes as it did when
/// that was all there was.
fn hash_tags(hash: &mut Fnv, state: &TreeState) {
    match state.requires.as_slice() {
        [] if state.matching == TagAsk::All => hash.field(b""),
        [one] if state.matching == TagAsk::All => hash.field(one.as_bytes()),
        tags => {
            hash.field(b"tags");
            hash.field(state.matching.word().as_bytes());
            hash.number(tags.len() as u128);
            tags.iter().for_each(|tag| hash.field(tag.as_bytes()));
        }
    }
}

/// What a saved record depends on: where each state is, what it holds and how
/// its rules go. Names of states are not part of it.
pub(crate) fn hash(
    tree: &StateTree,
    identities: &[(u32, Vec<u32>)],
    named: &BTreeMap<SymbolId, (&str, &Query)>,
) -> u64 {
    let mut hash = Fnv::new();
    // A record names parts by place: identities that say more than the places
    // make another part of the same shape in one of them a different tree.
    for (first, held) in identities {
        hash.field(b"ids");
        hash.number(u128::from(*first));
        held.iter().for_each(|id| hash.number(u128::from(*id)));
    }
    for variable in &tree.variables {
        hash.field(variable.start.word().as_bytes());
        hash.field(variable.start.shown().as_bytes());
    }
    for state in &tree.states {
        hash.number(state.parent.map_or(u128::MAX, u128::from));
        hash_tags(&mut hash, state);
        hash.field(state.asks.word().as_bytes());
        let (key, value) = state.asks.pair();
        hash.number(u128::from(key));
        hash.number(u128::from(value));
        if state.pick != TreePick::Ordered {
            hash.field(state.pick.word().as_bytes());
        }
        hash.number(u128::from(state.weight.0));
        hash.field(state.score.word().as_bytes());
        hash.number(u128::from(state.score.reads()));
        if let Some(need) = state.needs {
            hash.field(b"needs");
            hash.number(u128::from(need.variable));
            hash.number(u128::from(need.at_least.get().to_bits()));
        }
        for tag in &state.tags {
            hash.field(tag.as_bytes());
        }
        for task in &state.tasks {
            match task {
                TreeTask::Wait(seconds) => hash.number(u128::from(seconds.get().to_bits())),
                TreeTask::Game(name) => hash.field(name.as_bytes()),
                TreeTask::Do(act) => {
                    hash.field(act.word().as_bytes());
                    let handed = act.handed().into_iter();
                    let handed = handed.flat_map(|(give, units)| [give, units]);
                    for number in [act.key(), act.amount()].into_iter().chain(handed) {
                        hash.number(u128::from(number));
                    }
                }
                TreeTask::Talk(id) => {
                    hash.field(b"talk");
                    hash.number(id.map_or(0, |id| u128::from(id.number())));
                }
                TreeTask::Query(id, into) => {
                    hash.field(b"query");
                    let held = id.and_then(|id| named.get(&id));
                    hash.number(held.map_or(0, |(_, held)| u128::from(query::hash(held))));
                    hash.number(into.map_or(u128::MAX, u128::from));
                }
                TreeTask::Aim {
                    ability,
                    event,
                    target,
                } => {
                    hash.field(b"aim");
                    hash.number(u128::from(*ability));
                    hash.number(u128::from(*event));
                    hash.number(u128::from(*target));
                }
                TreeTask::Write {
                    variable,
                    add,
                    value,
                } => {
                    hash.field(b"write");
                    hash.number(u128::from(*variable));
                    hash.number(u128::from(*add));
                    hash.number(u128::from(value.get().to_bits()));
                }
            }
        }
        for TreeRule {
            id: _,
            when,
            to,
            priority,
            reselect,
        } in &state.rules
        {
            hash.field(when.word().as_bytes());
            match when {
                TreeWhen::After(seconds) => hash.number(u128::from(seconds.get().to_bits())),
                TreeWhen::Event(name) => hash.field(name.as_bytes()),
                TreeWhen::Tick | TreeWhen::Succeeded | TreeWhen::Failed | TreeWhen::Now => {}
            }
            hash.number(u128::from(*to));
            hash.number(match priority {
                RulePriority::Critical => 0,
                RulePriority::High => 1,
                RulePriority::Normal => 2,
            });
            hash.number(u128::from(*reselect));
        }
        hash.feed(&[0xff]);
    }
    hash.finish()
}
