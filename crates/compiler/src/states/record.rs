//! What a saved record of a tree depends on.

use super::{Named, query};
use crate::fnv::Fnv;
use visual::semantic::{
    Amount, RowRef, RulePriority, StateTree, TagAsk, TagGroup, TreePick, TreeRule, TreeScore,
    TreeState, TreeTask, TreeWhen, WatchPart,
};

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
    hash_groups(hash, &state.groups);
}

/// Nested conditions, when there are any.
fn hash_groups(hash: &mut Fnv, groups: &[TagGroup]) {
    if groups.is_empty() {
        return;
    }
    hash.field(b"groups");
    hash.number(groups.len() as u128);
    for group in groups {
        hash.field(group.matching.word().as_bytes());
        hash.number(group.tags.len() as u128);
        group.tags.iter().for_each(|tag| hash.field(tag.as_bytes()));
        hash_groups(hash, &group.groups);
    }
}

/// A row by its number, which the content a save reads is written with.
fn hash_row(hash: &mut Fnv, row: &RowRef) {
    match row {
        RowRef::Number(number) => hash.number(u128::from(*number)),
        RowRef::Named(name) => hash.field(name.as_bytes()),
    }
}

/// What a saved record depends on: where each state is, what it holds and how
/// its rules go. Names of states are not part of it.
pub(super) fn hash(tree: &StateTree, identities: &[(u32, Vec<u32>)], named: &Named<'_>) -> u64 {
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
        hash_row(&mut hash, &key);
        hash.number(u128::from(value));
        if state.pick != TreePick::Ordered {
            hash.field(state.pick.word().as_bytes());
        }
        hash.number(u128::from(state.weight.0));
        hash.field(state.score.word().as_bytes());
        match &state.score {
            TreeScore::None => hash.number(0),
            TreeScore::Variable(variable) => hash.number(u128::from(*variable)),
            TreeScore::Attribute(row) => hash_row(&mut hash, row),
        }
        if let Some(need) = state.needs {
            hash.field(b"needs");
            hash.number(u128::from(need.variable));
            hash.number(u128::from(need.at_least.get().to_bits()));
        }
        for held in &state.compares {
            hash.field(if held.or { b"or" } else { b"and" });
            hash.number(u128::from(held.variable));
            hash.field(held.op.word().as_bytes());
            match held.value {
                Amount::Fixed(value) => hash.number(u128::from(value.get().to_bits())),
                Amount::Variable(other) => {
                    hash.field(b"variable");
                    hash.number(u128::from(other));
                }
                Amount::Cell(_) => {}
            }
        }
        for tag in &state.tags {
            hash.field(tag.as_bytes());
        }
        if !state.effects.is_empty() {
            hash.field(b"effects");
            hash.number(state.effects.len() as u128);
            for name in &state.effects {
                hash.field(name.as_bytes());
            }
        }
        for task in &state.tasks {
            match task {
                TreeTask::Wait(seconds) => hash.number(u128::from(seconds.get().to_bits())),
                TreeTask::WaitFor(cell) => hash.field(cell.shown().as_bytes()),
                TreeTask::WaitAbout(wait, spread) => {
                    for held in [wait, spread] {
                        match held {
                            visual::semantic::Amount::Fixed(value) => {
                                hash.number(u128::from(value.get().to_bits()));
                            }
                            // No tree is written with a cell that was not read.
                            _ => hash.field(b"cell"),
                        }
                    }
                }
                TreeTask::Game(game) => {
                    hash.field(game.name.as_bytes());
                    if !game.values.is_empty() {
                        hash.field(b"values");
                        hash.number(game.values.len() as u128);
                    }
                    for value in &game.values {
                        if let Amount::Fixed(value) = value {
                            hash.number(u128::from(value.get().to_bits()));
                        }
                    }
                }
                TreeTask::Do(act) => {
                    hash.field(act.word().as_bytes());
                    hash_row(&mut hash, &act.key());
                    hash.number(u128::from(act.amount()));
                    if let Some((give, units)) = act.handed() {
                        hash_row(&mut hash, give);
                        hash.number(u128::from(units));
                    }
                }
                TreeTask::Talk(id) => {
                    hash.field(b"talk");
                    let own = id.map(|id| named.authored.get(&id).map_or(id, |held| *held));
                    hash.number(own.map_or(0, |id| u128::from(id.number())));
                }
                TreeTask::Query(id, into) => {
                    hash.field(b"query");
                    let held = id.and_then(|id| named.queries.get(&id));
                    hash.number(held.map_or(0, |(_, held)| u128::from(query::hash(held))));
                    hash.number(into.map_or(u128::MAX, u128::from));
                }
                TreeTask::Watch(watch) => {
                    hash.field(b"watch");
                    let held = watch.query.and_then(|id| named.queries.get(&id));
                    hash.number(held.map_or(0, |(_, held)| u128::from(query::hash(held))));
                    if let Amount::Fixed(every) = watch.every {
                        hash.number(u128::from(every.get().to_bits()));
                    }
                    for part in WatchPart::ALL {
                        hash.number(watch.held(part).map_or(u128::MAX, u128::from));
                    }
                }
                TreeTask::Aim {
                    ability,
                    event,
                    target,
                } => {
                    hash.field(b"aim");
                    hash_row(&mut hash, ability);
                    hash_row(&mut hash, event);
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
                TreeWhen::AfterCell(cell) => hash.field(cell.shown().as_bytes()),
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
