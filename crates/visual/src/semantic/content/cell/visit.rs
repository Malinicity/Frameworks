//! Every place of a document that holds a cell. Each struct is taken apart whole
//! and each enum matched case by case, and what holds no cell says which type it
//! is: a new field, a new case or a new type does not compile until it is placed.

use super::CellRef;
use crate::graph::{Float, SymbolId, Trigger};
use crate::semantic::content::{
    Act, Amount, Beat, Check, Dialogue, GameTask, Held, Offer, Query, QueryGenerator, QueryPick,
    QueryTest, RowRef, StateTree, TagAsk, TagGroup, Then, TreeCompare, TreeLink, TreeNeed,
    TreePick, TreeRule, TreeScore, TreeState, TreeTask, TreeValue, TreeVariable, TreeWhen, Watch,
    Weight,
};
use std::convert::Infallible;

type Visit<'a, E> = dyn FnMut(&mut CellRef) -> Result<(), E> + 'a;

/// A type that cannot hold a cell.
trait Cellless {}

macro_rules! cellless {
    ($($held:ty),*) => { $(impl Cellless for $held {})* };
}
cellless!(
    bool,
    u8,
    u16,
    u32,
    u64,
    i64,
    Float,
    Box<str>,
    SymbolId,
    RowRef,
    Then,
    Trigger
);
// Plain choices and the parts of a query: the cells of a query are all in `bound`.
cellless!(
    TagAsk,
    TagGroup,
    TreePick,
    Weight,
    TreeLink,
    QueryGenerator,
    QueryTest,
    QueryPick,
    crate::semantic::content::Compare,
    crate::semantic::content::RulePriority
);
impl<T: Cellless> Cellless for Option<T> {}
impl<T: Cellless> Cellless for Vec<T> {}
impl<T: Cellless> Cellless for Box<T> {}
impl<A: Cellless, B: Cellless> Cellless for (A, B) {}

fn none<T: Cellless>(_: &T) {}

impl Held {
    /// Every cell it reads, which `visit` may change.
    pub(crate) fn each_cell<E>(&mut self, visit: &mut Visit<'_, E>) -> Result<(), E> {
        match self {
            Self::Query(held) => query(held, visit),
            Self::StateTree(held) => tree(held, visit),
            Self::Dialogue(held) => dialogue(held, visit),
            // The cells of a table are values, and these three hold no number of a table.
            Self::Table(_) | Self::Timeline(_) | Self::Widget(_) | Self::Animation(_) => Ok(()),
        }
    }

    /// The same when nothing can be refused.
    pub(crate) fn visit_cells(&mut self, mut visit: impl FnMut(&mut CellRef)) {
        let done: Result<(), Infallible> = self.each_cell(&mut |cell| {
            visit(cell);
            Ok(())
        });
        match done {
            Ok(()) => {}
            Err(never) => match never {},
        }
    }
}

fn query<E>(held: &mut Query, visit: &mut Visit<'_, E>) -> Result<(), E> {
    let Query {
        volume,
        targets,
        mask,
        generator,
        tests,
        pick,
        issued,
        bound,
    } = held;
    none(volume);
    none(targets);
    none(mask);
    none(generator);
    none(tests);
    none(pick);
    none(issued);
    bound.iter_mut().try_for_each(|(_, cell)| visit(cell))
}

fn tree<E>(held: &mut StateTree, visit: &mut Visit<'_, E>) -> Result<(), E> {
    let StateTree {
        states,
        variables,
        issued,
    } = held;
    none(issued);
    for held in variables {
        variable(held);
    }
    states.iter_mut().try_for_each(|held| state(held, visit))
}

fn variable(held: &TreeVariable) {
    let TreeVariable { id, name, start } = held;
    none(id);
    none(name);
    match start {
        TreeValue::Flag(value) => none(value),
        TreeValue::Whole(value) => none(value),
        TreeValue::Number(value) => none(value),
        TreeValue::Attribute(row) | TreeValue::Items(row) | TreeValue::Ready(row) => none(row),
        TreeValue::Ratio(of, over) => {
            none(of);
            none(over);
        }
        TreeValue::Distance(to) => none(to),
        TreeValue::Place | TreeValue::Actor => {}
    }
}

fn state<E>(held: &mut TreeState, visit: &mut Visit<'_, E>) -> Result<(), E> {
    let TreeState {
        id,
        name,
        parent,
        requires,
        matching,
        groups,
        asks,
        needs,
        compares,
        pick,
        weight,
        score,
        runs,
        breakpoint,
        trigger,
        tags,
        effects,
        tasks,
        task_ids,
        optional,
        rules,
    } = held;
    none(id);
    none(name);
    none(parent);
    none(requires);
    none(matching);
    none(groups);
    check(asks);
    if let Some(TreeNeed { variable, at_least }) = needs {
        none(variable);
        none(at_least);
    }
    none(pick);
    none(weight);
    match score {
        TreeScore::None => {}
        TreeScore::Variable(held) => none(held),
        TreeScore::Attribute(row) => none(row),
    }
    none(runs);
    none(breakpoint);
    none(trigger);
    none(tags);
    none(effects);
    none(task_ids);
    none(optional);
    for held in compares {
        let TreeCompare {
            or,
            variable,
            op,
            value,
        } = held;
        none(or);
        none(variable);
        none(op);
        amount(value, visit)?;
    }
    for held in tasks {
        task(held, visit)?;
    }
    for held in rules {
        rule(held, visit)?;
    }
    Ok(())
}

fn amount<E>(held: &mut Amount, visit: &mut Visit<'_, E>) -> Result<(), E> {
    match held {
        Amount::Fixed(value) => {
            none(value);
            Ok(())
        }
        Amount::Cell(cell) => visit(cell),
        Amount::Variable(at) => {
            none(at);
            Ok(())
        }
    }
}

fn task<E>(held: &mut TreeTask, visit: &mut Visit<'_, E>) -> Result<(), E> {
    match held {
        TreeTask::Wait(seconds) => none(seconds),
        TreeTask::WaitFor(cell) => visit(cell)?,
        TreeTask::WaitAbout(wait, spread) => {
            amount(wait, visit)?;
            amount(spread, visit)?;
        }
        TreeTask::Game(GameTask { name, values }) => {
            none(name);
            for value in values {
                amount(value, visit)?;
            }
        }
        TreeTask::Do(held) => act(held),
        TreeTask::Talk(dialogue) => none(dialogue),
        TreeTask::Query(query, into) => {
            none(query);
            none(into);
        }
        TreeTask::Watch(Watch {
            query,
            into,
            every,
            seen,
            distance,
            unseen,
        }) => {
            none(query);
            none(into);
            none(seen);
            none(distance);
            none(unseen);
            amount(every, visit)?;
        }
        TreeTask::Aim {
            ability,
            event,
            target,
        } => {
            none(ability);
            none(event);
            none(target);
        }
        TreeTask::Write {
            variable,
            add,
            value,
        } => {
            none(variable);
            none(add);
            none(value);
        }
    }
    Ok(())
}

fn rule<E>(held: &mut TreeRule, visit: &mut Visit<'_, E>) -> Result<(), E> {
    let TreeRule {
        id,
        when,
        to,
        priority,
        reselect,
    } = held;
    none(id);
    none(to);
    none(priority);
    none(reselect);
    match when {
        TreeWhen::After(seconds) => none(seconds),
        TreeWhen::AfterCell(cell) => visit(cell)?,
        TreeWhen::Event(name) => none(name),
        TreeWhen::Tick | TreeWhen::Succeeded | TreeWhen::Failed | TreeWhen::Now => {}
    }
    Ok(())
}

/// A dialogue reads no cell today; it is taken apart so that it cannot begin to unseen.
fn dialogue<E>(held: &Dialogue, _: &mut Visit<'_, E>) -> Result<(), E> {
    let Dialogue { beats } = held;
    for beat in beats {
        match beat {
            Beat::Say {
                speaker,
                text,
                then,
            } => {
                none(speaker);
                none(text);
                none(then);
            }
            Beat::Offer { options } => options.iter().for_each(offer),
            Beat::Ask { into, then } => {
                none(into);
                none(then);
            }
            Beat::Wait { millis, then } => {
                none(millis);
                none(then);
            }
            Beat::Event { key, then } => {
                none(key);
                none(then);
            }
            Beat::Call { dialogue, then } => {
                none(dialogue);
                none(then);
            }
            Beat::Do { act: held, then } => {
                act(held);
                none(then);
            }
            Beat::Branch {
                checks,
                then,
                otherwise,
            } => {
                checks.iter().for_each(check);
                none(then);
                none(otherwise);
            }
            Beat::Random { ways } => none(ways),
        }
    }
    Ok(())
}

fn offer(held: &Offer) {
    let Offer {
        text,
        disabled,
        shown,
        usable,
        then,
    } = held;
    none(text);
    none(disabled);
    shown.iter().chain(usable).for_each(check);
    none(then);
}

fn check(held: &Check) {
    match held {
        Check::Always => {}
        Check::Item { key, at_least } | Check::Attribute { key, at_least } => {
            none(key);
            none(at_least);
        }
        Check::Quest { key, state } => {
            none(key);
            none(state);
        }
        Check::Tag { key } => none(key),
        Check::Number { key, at_least } => {
            none(key);
            none(at_least);
        }
    }
}

fn act(held: &Act) {
    match held {
        Act::SendEvent(row)
        | Act::AddTag(row)
        | Act::RemoveTag(row)
        | Act::StartQuest(row)
        | Act::QuestEvent(row)
        | Act::PlayCue(row)
        | Act::ActivateAbility(row) => none(row),
        Act::GiveItem { key, count } | Act::TakeItem { key, count } => {
            none(key);
            none(count);
        }
        Act::Trade {
            key,
            count,
            give,
            units,
        } => {
            none(key);
            none(count);
            none(give);
            none(units);
        }
        Act::Count(key) => none(key),
        Act::SetNumber { key, count } | Act::AddNumber { key, count } => {
            none(key);
            none(count);
        }
    }
}
