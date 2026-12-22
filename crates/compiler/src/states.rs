//! State trees written as the Rust of the state tree runtime: the states are
//! numbers, choosing and ticking are a `match`, and the paths are constants.

use crate::dialogue::words::{action, upper};
use crate::emit::quoted;
use crate::fnv::Fnv;
use std::collections::{BTreeMap, BTreeSet};
use visual::graph::SymbolId;
use visual::semantic::{
    Act, Check, RulePriority, StateTree, Symbols, TreeRule, TreeTask, TreeWhen,
};

mod code;

/// The section of every state tree the symbols hold, or `None` when they hold
/// none.
pub(crate) fn states(symbols: &Symbols) -> Result<Option<String>, &'static str> {
    let trees: Vec<(&str, &StateTree)> = symbols
        .contents
        .iter()
        .filter_map(|held| Some((&*held.name, held.state_tree()?)))
        .collect();
    if trees.is_empty() {
        return Ok(None);
    }
    let talks: BTreeMap<SymbolId, &str> = symbols
        .contents
        .iter()
        .filter_map(|held| held.dialogue().map(|_| (held.id, &*held.name)))
        .collect();
    let local = crate::host::local_rows(symbols);
    let mut modules = BTreeSet::new();
    let mut tags = BTreeSet::new();
    let mut out = String::new();
    let mut listed = Vec::new();
    for (name, tree) in &trees {
        let module = ["tree_", &upper(name).to_ascii_lowercase()].concat();
        if !modules.insert(module.clone()) {
            return Err("Two state trees have names that compile to the same identifier.");
        }
        let words = Words::of(tree);
        tags.extend(words.tags.iter().map(|tag| String::from(*tag)));
        let duties = duties(tree, &talks, local.as_deref())?;
        out.push_str(&code::tree(&module, name, tree, &words, &duties));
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
    out.push_str(&declared(&tags));
    Ok(Some(out))
}

/// Whether a tree reaches beyond the gameplay world: only a game installed with
/// its tables can answer it.
pub(crate) fn tied(symbols: &Symbols) -> bool {
    let mut states = symbols
        .contents
        .iter()
        .filter_map(|held| held.state_tree())
        .flat_map(|tree| &tree.states);
    states.any(|state| {
        let asks = matches!(state.asks, Check::Item { .. } | Check::Quest { .. });
        let does = |task: &TreeTask| matches!(task, TreeTask::Do(_) | TreeTask::Talk(_));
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
    talks: &BTreeMap<SymbolId, &str>,
    local: Option<&[bool]>,
) -> Result<Vec<Duty>, &'static str> {
    let mut out = Vec::new();
    for (state, held) in tree.states.iter().enumerate() {
        for (slot, task) in held.tasks.iter().enumerate() {
            let said = match task {
                TreeTask::Do(act) => done(*act, local)?,
                TreeTask::Talk(id) => {
                    let id = id.ok_or("A state runs a dialogue that is not chosen.")?;
                    let name = talks
                        .get(&id)
                        .ok_or("A state runs a dialogue that is not in the document.")?;
                    ["Some(Duty::Talk(", &quoted(name), "))"].concat()
                }
                TreeTask::Wait(_) | TreeTask::Game(_) => continue,
            };
            out.push(Duty { state, slot, said });
        }
    }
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
            if !state.requires.is_empty() {
                place(&mut words.tags, &state.requires);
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

/// What a saved record depends on: where each state is, what it holds and how
/// its rules go. Names of states are not part of it.
pub(crate) fn hash(tree: &StateTree) -> u64 {
    let mut hash = Fnv::new();
    for state in &tree.states {
        hash.number(state.parent.map_or(u128::MAX, u128::from));
        hash.field(state.requires.as_bytes());
        hash.field(state.asks.word().as_bytes());
        let (key, value) = state.asks.pair();
        hash.number(u128::from(key));
        hash.number(u128::from(value));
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
            }
        }
        for TreeRule { when, to, priority } in &state.rules {
            hash.field(when.word().as_bytes());
            match when {
                TreeWhen::After(seconds) => hash.number(u128::from(seconds.get().to_bits())),
                TreeWhen::Event(name) => hash.field(name.as_bytes()),
                TreeWhen::Tick | TreeWhen::Succeeded | TreeWhen::Failed => {}
            }
            hash.number(u128::from(*to));
            hash.number(match priority {
                RulePriority::Critical => 0,
                RulePriority::High => 1,
                RulePriority::Normal => 2,
            });
        }
        hash.feed(&[0xff]);
    }
    hash.finish()
}
