//! What the panel of a state tree asks for.

use visual::graph::SymbolId;
use visual::semantic::{Compare, RulePriority, TreeField, TreePick, VariablePart, WatchPart};

#[derive(Clone, Debug)]
pub enum Msg {
    /// Choose the state the fields are about.
    Open(usize),
    AddState,
    Remove,
    Shift(bool),
    /// A task of this kind: `game`, `wait`, `do`, `talk` or `query`.
    AddTask(&'static str),
    /// Another kind of condition or act, and the dialogue or query a task runs.
    PickAsks(&'static str),
    PickAct(usize, &'static str),
    Talk(usize, SymbolId),
    Query(usize, SymbolId),
    RemoveTask(usize),
    /// Whether the state can do without the task, the other way around.
    Optional(usize),
    AddRule,
    RemoveRule(usize),
    /// Change places of a rule or a task with the one before or after it.
    ShiftRule(usize, bool),
    ShiftTask(usize, bool),
    Type(TreeField, String),
    Commit(TreeField),
    /// A word chosen for a field, which takes effect at once.
    Set(TreeField, &'static str),
    /// Choices made from a list take effect at once.
    Row(TreeField, String),
    When(usize, &'static str),
    To(usize, u16),
    Priority(usize, RulePriority),
    /// Whether a rule enters again a target that is active already.
    Reselect(usize, bool),
    AddVariable,
    RemoveVariable(usize),
    PickKind(usize, &'static str),
    TypeVariable(usize, VariablePart, String),
    CommitVariable(usize, VariablePart),
    /// The row a variable is read from, chosen by its name.
    PickSource(usize, VariablePart, String),
    /// The variable the open state needs, or none.
    PickNeeds(Option<u16>),
    /// A further condition of the open state, on the variable it starts on.
    AddCompare(u16),
    RemoveCompare(usize),
    /// Whether a further condition is enough alone instead of one more.
    CompareJoin(usize, bool),
    CompareVariable(usize, u16),
    CompareOp(usize, Compare),
    /// A task that sets a variable.
    AddWrite(u16),
    /// A task that activates an ability on the actor of a variable.
    AddAim(u16),
    /// Which actor variable such a task aims at.
    PickTarget(usize, u16),
    /// Which variable a task writes, and whether it adds to it.
    PickWrite(usize, u16, bool),
    /// The place variable a query task writes into.
    PickInto(usize, Option<u16>),
    /// Whether a query task asks again while its state is active.
    PickWatching(usize, bool),
    /// Which variable such a task keeps one thing it sees in.
    PickWatched(usize, WatchPart, Option<u16>),
    /// How the open state chooses among its children.
    PickChildren(TreePick),
    /// Where the open state's score comes from, and the variable it takes.
    PickScore(&'static str),
    ScoreVariable(u16),
    /// The tree the open state runs, or none.
    PickRuns(Option<SymbolId>),
    /// Which of ours a variable of the linked tree is, or its own.
    PickUse(Box<str>, Option<u16>),
    /// Whether a debug run stops when the open state is entered.
    Breakpoint(bool),
}
