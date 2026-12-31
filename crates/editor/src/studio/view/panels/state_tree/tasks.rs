//! The condition of a state and its tasks, as the panel shows them.

use super::variables::{offered, takes_number, variable_picker};
use super::{Named, TreeValue, WIDE, labelled, say, words};
use crate::dropdown::pick_list;
use crate::studio::contents::{TreeMsg, lost_row};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::uniform::uniform;
use iced::Element;
use iced::widget::{Row, checkbox, column, row};
use std::fmt;
use visual::graph::SymbolId;
use visual::semantic::{
    ACTS, ActPart, AskPart, CHECKS, Check, REMOVED, STATES, StateTree, TreeField, TreeState,
    TreeTask, WatchPart,
};
use visual::semantic::{RowIndex, RowKind, RowRef};

/// How a task writes its variable.
const SET: &str = "set";
const ADD: &str = "add";

/// What a state cannot do: the numbers of a dialogue are its own.
const NOT_A_TREE: [&str; 3] = ["count", "set", "add"];

/// A row offered to a field: shown by its name, stored as the number its table
/// counts it by.
#[derive(Clone, PartialEq)]
pub(super) struct RowAt {
    pub(super) number: u32,
    pub(super) name: String,
}

impl fmt::Display for RowAt {
    fn fmt(&self, shown: &mut fmt::Formatter<'_>) -> fmt::Result {
        shown.write_str(&self.name)
    }
}

/// The rows of the table `reads` names, each with its number counted as that
/// table counts.
pub(super) fn rows_of(rows: &RowIndex, reads: (&str, u32)) -> Vec<RowAt> {
    let kind = RowKind::of(reads.0).into_iter();
    let named = kind.flat_map(|kind| rows.rows(kind));
    let named = named.map(|(number, name)| RowAt {
        number,
        name: name.into(),
    });
    named.collect()
}

/// The entry a field shows for the row it holds: that row, or what it says instead.
pub(super) fn chosen_row(
    index: &RowIndex,
    reads: (&str, u32),
    offered: &[RowAt],
    held: &RowRef,
) -> Option<RowAt> {
    let kind = RowKind::of(reads.0)?;
    let found = held
        .name()
        .and_then(|name| offered.iter().find(|row| row.name == name));
    Some(match found {
        Some(found) => found.clone(),
        None => RowAt {
            // Zero for a name, which the list has no number for.
            number: held.number().iter().sum(),
            name: lost_row(index, kind, held),
        },
    })
}

/// A field that picks a row is titled by its table, since a name is picked;
/// one that is typed asks for the number.
fn row_title(stands: Option<&((&'static str, u32), RowRef)>) -> &'static str {
    stands.map_or("Row number", |((table, _), _)| table)
}

/// The variables a task that asks again keeps what it sees in.
const KEPT: [(&str, WatchPart); 3] = [
    ("Keeps whether seen in", WatchPart::Seen),
    ("Keeps distance in", WatchPart::Distance),
    ("Keeps seconds unseen in", WatchPart::Unseen),
];

/// The place or actor variable the query task at `at` writes into.
fn into_picker<'a>(
    line: Row<'a, Message>,
    tree: &StateTree,
    at: usize,
    into: Option<u16>,
) -> Row<'a, Message> {
    let places = offered(tree, true, |value| {
        matches!(value, TreeValue::Place | TreeValue::Actor)
    });
    if places.len() > 1 || into == Some(REMOVED) {
        let pick = move |into| say(TreeMsg::PickInto(at, into));
        return line.push(variable_picker("Writes found into", places, into, pick));
    }
    line
}

/// Whether the query task at `at` asks again while its state is active.
fn asks_again<'a>(at: usize, again: bool) -> Element<'a, Message> {
    let turned = move |again| say(TreeMsg::PickWatching(at, again));
    let held = checkbox(again)
        .label("Asks again")
        .size(14)
        .text_size(11)
        .on_toggle(turned);
    let taken = Some(say(TreeMsg::PickWatching(at, !again)));
    crate::access::check("Asks again", again, taken, held)
}

impl Studio {
    /// The query the task at `at` runs.
    fn query_picker<'a>(
        &'a self,
        at: usize,
        id: Option<SymbolId>,
        queries: &[Named],
    ) -> Element<'a, Message> {
        let now = queries.iter().find(|held| Some(held.id) == id).cloned();
        let go = move |held: Named| say(TreeMsg::Query(at, held.id));
        let picker = pick_list(queries.to_vec(), now.clone(), go)
            .placeholder("Choose a query")
            .text_size(11)
            .width(WIDE);
        let chosen = crate::access::choice("Runs query", queries.to_vec(), now, go, picker);
        labelled("Runs query", chosen)
    }

    /// What must hold besides the tag for the state to be chosen.
    pub(super) fn state_asks<'a>(&'a self, state: &TreeState) -> Element<'a, Message> {
        let pick = |word| say(TreeMsg::PickAsks(word));
        let now = state.asks.word();
        let mut line = row![words("Also needs", CHECKS.to_vec(), now, pick)]
            .spacing(8)
            .align_y(iced::alignment::Vertical::Bottom);
        if state.asks != Check::Always {
            let key = TreeField::Asks(AskPart::Key);
            let stands = state.asks.reads().map(|reads| (reads, state.asks.pair().0));
            line = line.push(self.row_input(state, row_title(stands.as_ref()), key, stands));
            line = line.push(match &state.asks {
                &Check::Quest { state: at, .. } => {
                    let held = STATES.iter().zip(0u8..).find(|(_, n)| *n == at);
                    let now = held.map_or("locked", |(word, _)| *word);
                    let pick = |word: &'static str| {
                        let part = TreeField::Asks(AskPart::Value);
                        say(TreeMsg::Set(part, word))
                    };
                    words("Quest state", STATES.to_vec(), now, pick)
                }
                _ => {
                    let value = TreeField::Asks(AskPart::Value);
                    self.state_input(state, "At least", value)
                }
            });
        }
        line.wrap().into()
    }

    /// A row is chosen by its name; a number that stands for no row is typed.
    pub(super) fn row_input<'a>(
        &'a self,
        state: &TreeState,
        label: &'static str,
        part: TreeField,
        stands: Option<((&'static str, u32), RowRef)>,
    ) -> Element<'a, Message> {
        let Some((reads, held)) = stands else {
            return self.state_input(state, label, part);
        };
        let index = self.project_rows();
        let rows = rows_of(&index, reads);
        let now = chosen_row(&index, reads, &rows, &held);
        let pick = move |row: RowAt| say(TreeMsg::Row(part, row.name));
        let picker = pick_list(rows.clone(), now.clone(), pick)
            .placeholder("no such row")
            .text_size(11)
            .width(WIDE);
        labelled(label, crate::access::choice(label, rows, now, pick, picker))
    }

    pub(super) fn state_tasks<'a>(
        &'a self,
        tree: &StateTree,
        state: &TreeState,
        dialogues: &[Named],
        queries: &[Named],
    ) -> Element<'a, Message> {
        let mut tasks = column![].spacing(8);
        for (at, task) in state.tasks.iter().enumerate() {
            let mut line = row![].spacing(8).align_y(iced::alignment::Vertical::Bottom);
            line = match task {
                TreeTask::Wait(_) | TreeTask::WaitFor(_) | TreeTask::WaitAbout(..) => {
                    let part = TreeField::Task(at);
                    line.push(self.state_input(state, "Wait, in seconds", part))
                }
                TreeTask::Game(_) => {
                    let part = TreeField::Task(at);
                    let given = TreeField::Given(at);
                    line.push(self.state_input(state, "Task of the game", part))
                        .push(self.state_input(state, "Values: numbers or @cells", given))
                }
                TreeTask::Do(act) => {
                    let pick = move |word| say(TreeMsg::PickAct(at, word));
                    let offered = ACTS
                        .iter()
                        .copied()
                        .filter(|word| !NOT_A_TREE.contains(word));
                    let chosen = words("Action", offered.collect(), act.word(), pick);
                    let part = |part| TreeField::Act(at, part);
                    let stands = act.reads().map(|reads| (reads, act.key()));
                    let title = row_title(stands.as_ref());
                    let key = self.row_input(state, title, part(ActPart::Key), stands);
                    let mut line = line.push(chosen).push(key);
                    if act.count().is_some() {
                        line = line.push(self.state_input(state, "Count", part(ActPart::Count)));
                    }
                    if let Some((give, _)) = act.handed() {
                        let stands = Some((("Item", 0), give.clone()));
                        let given = part(ActPart::Give);
                        line = line
                            .push(self.row_input(state, "Gives item", given, stands))
                            .push(self.state_input(state, "Gives count", part(ActPart::Units)));
                    }
                    line
                }
                TreeTask::Talk(id) => {
                    let now = dialogues.iter().find(|held| Some(held.id) == *id).cloned();
                    let go = move |held: Named| say(TreeMsg::Talk(at, held.id));
                    let picker = pick_list(dialogues.to_vec(), now.clone(), go)
                        .placeholder("Choose a dialogue")
                        .text_size(11)
                        .width(WIDE);
                    let chosen =
                        crate::access::choice("Runs dialogue", dialogues.to_vec(), now, go, picker);
                    line.push(labelled("Runs dialogue", chosen))
                }
                TreeTask::Query(id, into) => {
                    let line = line.push(self.query_picker(at, *id, queries));
                    let line = into_picker(line, tree, at, *into);
                    line.push(asks_again(at, false))
                }
                TreeTask::Watch(watch) => {
                    let line = line.push(self.query_picker(at, watch.query, queries));
                    let line = into_picker(line, tree, at, watch.into);
                    let every = TreeField::Every(at);
                    let mut line = line.push(asks_again(at, true)).push(self.state_input(
                        state,
                        "Every: seconds or @cell",
                        every,
                    ));
                    for (title, part) in KEPT {
                        let held = watch.held(part);
                        let fitting = offered(tree, true, move |value| part.takes(value));
                        if fitting.len() > 1 || held == Some(REMOVED) {
                            let pick = move |to| say(TreeMsg::PickWatched(at, part, to));
                            line = line.push(variable_picker(title, fitting, held, pick));
                        }
                    }
                    line
                }
                TreeTask::Aim {
                    ability,
                    event,
                    target,
                } => {
                    let target = *target;
                    let part = |part| TreeField::Act(at, part);
                    let stands = Some((("Ability", 0), ability.clone()));
                    let sent = Some((("Tag", 0), event.clone()));
                    let actors = offered(tree, false, |value| *value == TreeValue::Actor);
                    let pick = move |to: Option<u16>| {
                        let to = match to {
                            Some(to) => to,
                            None => target,
                        };
                        say(TreeMsg::PickTarget(at, to))
                    };
                    line.push(self.row_input(state, "Ability row", part(ActPart::Key), stands))
                        .push(self.row_input(state, "Event tag row", part(ActPart::Event), sent))
                        .push(variable_picker("Target", actors, Some(target), pick))
                }
                TreeTask::Write { variable, add, .. } => {
                    let (variable, add) = (*variable, *add);
                    let numbers = offered(tree, false, takes_number);
                    let pick = move |to: Option<u16>| {
                        let to = match to {
                            Some(to) => to,
                            None => variable,
                        };
                        say(TreeMsg::PickWrite(at, to, add))
                    };
                    let mode = move |word| say(TreeMsg::PickWrite(at, variable, word == ADD));
                    let now = if add { ADD } else { SET };
                    line.push(variable_picker("Variable", numbers, Some(variable), pick))
                        .push(words("How", vec![SET, ADD], now, mode))
                        .push(self.state_input(state, "Value", TreeField::Written(at)))
                }
            };
            let optional = state.is_optional(at);
            let flipped = move |_| say(TreeMsg::Optional(at));
            let may_fail = checkbox(optional)
                .label("Optional")
                .size(14)
                .text_size(11)
                .on_toggle(flipped);
            let taken = Some(say(TreeMsg::Optional(at)));
            let line = line.push(crate::access::check("Optional", optional, taken, may_fail));
            let up = (at > 0).then(|| say(TreeMsg::ShiftTask(at, true)));
            let down = (at + 1 < state.tasks.len()).then(|| say(TreeMsg::ShiftTask(at, false)));
            let delete = action("Delete task", Some(say(TreeMsg::RemoveTask(at))));
            let tools = uniform([action("Move up", up), action("Move down", down), delete]);
            tasks = tasks.push(line.push(tools).wrap());
        }
        let add = |label, kind| action(label, Some(say(TreeMsg::AddTask(kind))));
        let first = (0u16..)
            .zip(&tree.variables)
            .find(|(_, held)| takes_number(&held.start));
        let write = first.map(|(at, _)| say(TreeMsg::AddWrite(at)));
        let actor = (0u16..)
            .zip(&tree.variables)
            .find(|(_, held)| held.start == TreeValue::Actor);
        let aim = actor.map(|(at, _)| say(TreeMsg::AddAim(at)));
        tasks = tasks.push(uniform([
            add("+  Game task", "game"),
            add("+  Wait", "wait"),
            add("+  Action", "do"),
            add("+  Dialogue", "talk"),
            add("+  Query", "query"),
            action("+  Set variable", write),
            action("+  Aim ability", aim),
        ]));
        tasks.into()
    }
}
