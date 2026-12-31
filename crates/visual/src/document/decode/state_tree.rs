//! The record of a state tree.

use super::super::dialect::Dialect;
use super::super::{FormatError, Problem};
use super::dialogue::{self, act, check, row};
use super::lines::{Line, Lines};
use super::node::does;
use super::symbols::identity;
use super::{admit, reserve};
use crate::graph::{Float, Trigger, Watched};
use crate::semantic::{
    Amount, CellRef, Check, Compare, Content, GameTask, Held, MAX_STATE_COMPARES, MAX_STATE_RULES,
    MAX_STATE_TAGS, MAX_STATE_TASKS, MAX_STATES, MAX_TASK_VALUES, MAX_TREE_VARIABLES, PRIORITIES,
    REMOVED, StateTree, Symbols, TagAsk, TagGroup, TreeCompare, TreeLink, TreeNeed, TreePick,
    TreeRule, TreeScore, TreeState, TreeTask, TreeValue, TreeVariable, TreeWhen, Watch, WatchPart,
    Weight,
};

pub(super) fn state_tree(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let id = identity(&mut head)?;
    let name = head.text()?.into_boxed_str();
    head.finish()?;
    let mut held = StateTree::default();
    let mut identified = false;
    loop {
        let mut line = lines.required()?;
        let word = line.word()?;
        if word == "end" {
            line.keyword("statetree")?;
            line.finish()?;
            // Without the line the parts are numbered by where they are.
            if !identified && !held.number() {
                return Err(line.fail(Problem::Malformed));
            }
            reserve(&mut symbols.contents, line.number())?;
            let what = Held::StateTree(held);
            symbols.contents.push(Content { id, name, what });
            return Ok(());
        }
        if identified {
            return Err(line.fail(Problem::Malformed));
        }
        if word == "ids" {
            identify(&mut line, &mut held)?;
            identified = true;
        } else if word == "variable" && held.states.is_empty() {
            admit(&line, held.variables.len(), MAX_TREE_VARIABLES)?;
            let variable = variable(&mut line, dialect)?;
            reserve(&mut held.variables, line.number())?;
            held.variables.push(variable);
        } else if word == "state" {
            admit(&line, held.states.len(), MAX_STATES)?;
            let state = state(&mut line)?;
            reserve(&mut held.states, line.number())?;
            held.states.push(state);
        } else {
            let misplaced = line.fail(Problem::Malformed);
            let state = held.states.last_mut().ok_or(misplaced)?;
            part(word, &mut line, state, dialect)?;
        }
        line.finish()?;
    }
}

/// The counter of a tree and the identity of each of its parts, in order.
fn identify(line: &mut Line<'_>, held: &mut StateTree) -> Result<(), FormatError> {
    let (issued, identities) = counted(line)?;
    let whole = held.identify(issued, &identities);
    whole.then_some(()).ok_or(line.fail(Problem::Malformed))
}

/// What an `ids` line says: a counter and the identities it gave.
pub(super) fn counted(line: &mut Line<'_>) -> Result<(u32, Vec<u32>), FormatError> {
    let issued = line.parse()?;
    let mut identities = Vec::new();
    while !line.is_done() {
        reserve(&mut identities, line.number())?;
        identities.push(line.parse()?);
    }
    Ok((issued, identities))
}

fn state(line: &mut Line<'_>) -> Result<TreeState, FormatError> {
    let name = line.text()?.into_boxed_str();
    let place = line.word()?;
    let parent = if place == "root" {
        None
    } else {
        let number = place.strip_prefix("under=");
        let number = number.and_then(|number| number.parse().ok());
        Some(number.ok_or(line.fail(Problem::Malformed))?)
    };
    Ok(TreeState {
        name,
        parent,
        ..TreeState::default()
    })
}

/// What the breakpoint of a state does, in the words of a node's line. A
/// state reads variables of its tree, and no output of a node.
fn trigger(line: &mut Line<'_>) -> Result<Option<Box<Trigger>>, FormatError> {
    let mut trigger = Trigger::default();
    while !line.is_done() {
        let word = line.word()?;
        does(line, word, &mut trigger)?;
    }
    let tree_only = |held| matches!(held, Watched::Variable(_));
    let whole = trigger.admit() && trigger.reads().all(tree_only);
    let malformed = line.fail(Problem::Malformed);
    whole.then(|| trigger.boxed()).ok_or(malformed)
}

fn variable(line: &mut Line<'_>, dialect: Dialect) -> Result<TreeVariable, FormatError> {
    let name = line.text()?.into_boxed_str();
    let start = TreeValue::of(line.word()?).ok_or(line.fail(Problem::Malformed))?;
    let start = match start {
        TreeValue::Place | TreeValue::Actor => start,
        TreeValue::Distance(_) if dialect.measures() => {
            let to = place(line.word()?);
            TreeValue::Distance(to.ok_or(line.fail(Problem::Malformed))?)
        }
        TreeValue::Distance(_) => return Err(line.fail(Problem::Malformed)),
        TreeValue::Attribute(_) => TreeValue::Attribute(row(line)?),
        TreeValue::Items(_) => TreeValue::Items(row(line)?),
        TreeValue::Ready(_) => TreeValue::Ready(row(line)?),
        TreeValue::Ratio(..) => TreeValue::Ratio(row(line)?, row(line)?),
        TreeValue::Flag(_) | TreeValue::Whole(_) | TreeValue::Number(_) => {
            let text = line.word()?;
            start
                .typed(text)
                .map_err(|_| line.fail(Problem::Malformed))?
        }
    };
    Ok(TreeVariable { id: 0, name, start })
}

fn number(line: &mut Line<'_>) -> Result<Float, FormatError> {
    let held = line.parse()?;
    Float::new(held).ok_or(line.fail(Problem::Malformed))
}

/// The place of a state or of a variable, or the word for one that was removed.
fn index(line: &mut Line<'_>) -> Result<u16, FormatError> {
    let word = line.word()?;
    place(word).ok_or(line.fail(Problem::Malformed))
}

fn place(word: &str) -> Option<u16> {
    match word {
        "gone" => Some(REMOVED),
        _ => word.parse().ok().filter(|at| *at != REMOVED),
    }
}

/// The number `word` says, or the table cell it is read from.
fn said(line: &Line<'_>, word: &str, binds: bool) -> Result<Amount, FormatError> {
    let held = if word.starts_with('@') {
        CellRef::of(word).filter(|_| binds).map(Amount::Cell)
    } else {
        let number = word.parse().ok().and_then(Float::new);
        number.map(Amount::Fixed)
    };
    held.ok_or(line.fail(Problem::Malformed))
}

fn amount(line: &mut Line<'_>, binds: bool) -> Result<Amount, FormatError> {
    let word = line.word()?;
    said(line, word, binds)
}

/// The name of a game task, then the values it is told with.
fn game(line: &mut Line<'_>, binds: bool) -> Result<GameTask, FormatError> {
    let name = line.text()?.into();
    let mut values = Vec::new();
    while !line.is_done() {
        if !binds {
            return Err(line.fail(Problem::Malformed));
        }
        admit(line, values.len(), MAX_TASK_VALUES)?;
        reserve(&mut values, line.number())?;
        values.push(amount(line, binds)?);
    }
    Ok(GameTask { name, values })
}

/// `needs <variable> <number>` is the first condition as it was always said;
/// `needs [or] <variable> <comparison> <value>` is every other one, where the
/// value may be `variable <place>`.
fn need(line: &mut Line<'_>, state: &mut TreeState, dialect: Dialect) -> Result<(), FormatError> {
    let binds = dialect.binds();
    let mut word = line.word()?;
    let or = word == "or";
    if or {
        word = line.word()?;
    }
    let variable = place(word).ok_or(line.fail(Problem::Malformed))?;
    let mut word = line.word()?;
    let op = Compare::of(word);
    if op.is_some() {
        word = line.word()?;
    }
    let value = if word == "variable" && dialect.senses() {
        Amount::Variable(index(line)?)
    } else {
        said(line, word, binds)?
    };
    let first = !or && op.is_none() && state.needs.is_none() && state.compares.is_empty();
    match value {
        Amount::Fixed(at_least) if first => {
            state.needs = Some(TreeNeed { variable, at_least });
        }
        value if binds => {
            admit(line, state.compares.len(), MAX_STATE_COMPARES)?;
            reserve(&mut state.compares, line.number())?;
            let op = match op {
                Some(op) => op,
                None => Compare::AtLeast,
            };
            state.compares.push(TreeCompare {
                or,
                variable,
                op,
                value,
            });
        }
        _ => return Err(line.fail(Problem::Malformed)),
    }
    Ok(())
}

/// `<query> [into <place>] [every <seconds> [seen <flag>] [distance <number>]
/// [unseen <number>]]`: with `every` it asks again.
fn query(line: &mut Line<'_>, dialect: Dialect) -> Result<TreeTask, FormatError> {
    let query = dialogue::target(line)?;
    let mut word = (!line.is_done()).then(|| line.word()).transpose()?;
    let mut into = None;
    if word == Some("into") {
        into = Some(index(line)?);
        word = (!line.is_done()).then(|| line.word()).transpose()?;
    }
    match word {
        None => return Ok(TreeTask::Query(query, into)),
        Some("every") if dialect.senses() => {}
        Some(_) => return Err(line.fail(Problem::Malformed)),
    }
    let mut watch = Watch {
        query,
        into,
        every: amount(line, dialect.binds())?,
        seen: None,
        distance: None,
        unseen: None,
    };
    while !line.is_done() {
        let part = match line.word()? {
            "seen" => WatchPart::Seen,
            "distance" => WatchPart::Distance,
            "unseen" => WatchPart::Unseen,
            _ => return Err(line.fail(Problem::Malformed)),
        };
        let at = index(line)?;
        if watch.held_mut(part).replace(at).is_some() {
            return Err(line.fail(Problem::Malformed));
        }
    }
    Ok(TreeTask::Watch(watch))
}

/// One line of what the last state holds.
fn part(
    word: &str,
    line: &mut Line<'_>,
    state: &mut TreeState,
    dialect: Dialect,
) -> Result<(), FormatError> {
    let binds = dialect.binds();
    match word {
        "requires" if state.requires.len() < MAX_STATE_TAGS => {
            state.requires.push(line.text()?.into());
        }
        "group" => {
            admit(line, state.groups.len(), MAX_STATE_TAGS)?;
            reserve(&mut state.groups, line.number())?;
            let group = TagGroup::read(&line.text()?).ok_or(line.fail(Problem::Malformed))?;
            state.groups.push(group);
        }
        "effect" => {
            admit(line, state.effects.len(), MAX_STATE_TAGS)?;
            reserve(&mut state.effects, line.number())?;
            state.effects.push(line.text()?.into());
        }
        "match" if state.matching == TagAsk::All => {
            let word = line.word()?;
            let asked = TagAsk::of(word).filter(|asked| *asked != TagAsk::All);
            state.matching = asked.ok_or(line.fail(Problem::Malformed))?;
        }
        "asks" if state.asks == Check::Always => state.asks = check(line)?,
        "needs" => need(line, state, dialect)?,
        "pick" if state.pick == TreePick::Ordered => {
            state.pick = match line.word()? {
                "highest" => TreePick::Highest,
                "weighted" => TreePick::Weighted,
                _ => return Err(line.fail(Problem::Malformed)),
            };
        }
        "weight" => state.weight = Weight(line.parse()?),
        "score" if state.score == TreeScore::None => {
            state.score = match line.word()? {
                "variable" => TreeScore::Variable(index(line)?),
                "attribute" => TreeScore::Attribute(row(line)?),
                _ => return Err(line.fail(Problem::Malformed)),
            };
        }
        "breakpoint" if !state.breakpoint => {
            state.breakpoint = true;
            state.trigger = trigger(line)?;
        }
        "runs" if state.runs.is_none() => {
            let tree = dialogue::target(line)?.ok_or(line.fail(Problem::Malformed))?;
            state.runs = Some(TreeLink::new(tree));
        }
        "uses" => {
            let of = index(line)?;
            let name = line.text()?;
            let link = state.runs.as_mut().ok_or(line.fail(Problem::Malformed))?;
            if link.of(&name).is_some() || link.uses.len() >= MAX_TREE_VARIABLES {
                return Err(line.fail(Problem::Malformed));
            }
            link.bind(&name, Some(of));
        }
        "tag" => {
            admit(line, state.tags.len(), MAX_STATE_TAGS)?;
            reserve(&mut state.tags, line.number())?;
            state.tags.push(line.text()?.into());
        }
        "wait" | "game" | "do" | "talk" | "query" | "write" | "aim" => {
            admit(line, state.tasks.len(), MAX_STATE_TASKS)?;
            reserve(&mut state.tasks, line.number())?;
            let task = match word {
                "wait" => match (amount(line, binds)?, line.is_done()) {
                    (Amount::Variable(_), _) => return Err(line.fail(Problem::Malformed)),
                    (Amount::Fixed(seconds), true) => TreeTask::Wait(seconds),
                    (Amount::Cell(cell), true) => TreeTask::WaitFor(cell),
                    (seconds, false) => TreeTask::WaitAbout(seconds, amount(line, binds)?),
                },
                "do" => TreeTask::Do(act(line)?),
                "talk" => TreeTask::Talk(dialogue::target(line)?),
                "query" => query(line, dialect)?,
                "aim" => TreeTask::Aim {
                    ability: row(line)?,
                    event: row(line)?,
                    target: index(line)?,
                },
                "write" => {
                    let variable = index(line)?;
                    let add = match line.word()? {
                        "set" => false,
                        "add" => true,
                        _ => return Err(line.fail(Problem::Malformed)),
                    };
                    TreeTask::Write {
                        variable,
                        add,
                        value: number(line)?,
                    }
                }
                _ => TreeTask::Game(game(line, binds)?),
            };
            state.tasks.push(task);
        }
        "optional" => {
            let at: usize = line.parse()?;
            if at >= state.tasks.len() || state.is_optional(at) {
                return Err(line.fail(Problem::Malformed));
            }
            state.toggle_optional(at);
        }
        "rule" => {
            admit(line, state.rules.len(), MAX_STATE_RULES)?;
            reserve(&mut state.rules, line.number())?;
            let when = match line.word()? {
                "tick" => TreeWhen::Tick,
                "after" => match amount(line, binds)? {
                    Amount::Fixed(seconds) => TreeWhen::After(seconds),
                    Amount::Cell(cell) => TreeWhen::AfterCell(cell),
                    Amount::Variable(_) => return Err(line.fail(Problem::Malformed)),
                },
                "event" => TreeWhen::Event(line.text()?.into()),
                "succeeded" => TreeWhen::Succeeded,
                "failed" => TreeWhen::Failed,
                "now" => TreeWhen::Now,
                _ => return Err(line.fail(Problem::Malformed)),
            };
            let to: String = line.assignment("to=")?;
            let to = place(&to).ok_or(line.fail(Problem::Malformed))?;
            let word = line.word()?;
            let mut priorities = PRIORITIES.iter();
            let found = priorities.find(|(held, _)| *held == word);
            let (_, priority) = found.ok_or(line.fail(Problem::Malformed))?;
            let priority = *priority;
            let reselect = !line.is_done();
            if reselect && line.word()? != "reselect" {
                return Err(line.fail(Problem::Malformed));
            }
            state.rules.push(TreeRule {
                id: 0,
                when,
                to,
                priority,
                reselect,
            });
        }
        _ => return Err(line.fail(Problem::Malformed)),
    }
    Ok(())
}
