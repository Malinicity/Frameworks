//! The condition of a state and its tasks, as the panel shows them.

use super::{Named, WIDE, labelled, say, words};
use crate::studio::contents::TreeMsg;
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::{column, pick_list, row};
use visual::semantic::{
    ACTS, ActPart, AskPart, CHECKS, Check, STATES, TreeField, TreeState, TreeTask,
};

/// What a state cannot do: the numbers a dialogue keeps for good are its own.
const NOT_A_TREE: &str = "count";

impl Studio {
    /// What must hold besides the tag for the state to be chosen.
    pub(super) fn state_asks<'a>(&'a self, state: &TreeState) -> Element<'a, Message> {
        let pick = |word| say(TreeMsg::PickAsks(word));
        let now = state.asks.word();
        let mut line = row![words("Also needs", CHECKS.to_vec(), now, pick)]
            .spacing(8)
            .align_y(iced::alignment::Vertical::Bottom);
        if state.asks != Check::Always {
            let key = TreeField::Asks(AskPart::Key);
            line = line.push(self.state_input(state, "Row number", key));
            line = line.push(match state.asks {
                Check::Quest { state: at, .. } => {
                    let now = STATES.get(usize::from(at)).copied();
                    let pick = |word: &'static str| {
                        let part = TreeField::Asks(AskPart::Value);
                        say(TreeMsg::Set(part, word))
                    };
                    words(
                        "Quest state",
                        STATES.to_vec(),
                        now.unwrap_or("locked"),
                        pick,
                    )
                }
                _ => {
                    let value = TreeField::Asks(AskPart::Value);
                    self.state_input(state, "At least", value)
                }
            });
        }
        line.wrap().into()
    }

    pub(super) fn state_tasks<'a>(
        &'a self,
        state: &TreeState,
        dialogues: &[Named],
    ) -> Element<'a, Message> {
        let mut tasks = column![].spacing(8);
        for (at, task) in state.tasks.iter().enumerate() {
            let mut line = row![].spacing(8).align_y(iced::alignment::Vertical::Bottom);
            line = match task {
                TreeTask::Wait(_) => {
                    let part = TreeField::Task(at);
                    line.push(self.state_input(state, "Wait, in seconds", part))
                }
                TreeTask::Game(_) => {
                    let part = TreeField::Task(at);
                    line.push(self.state_input(state, "Task of the game", part))
                }
                TreeTask::Do(act) => {
                    let pick = move |word| say(TreeMsg::PickAct(at, word));
                    let offered = ACTS.iter().copied().filter(|word| *word != NOT_A_TREE);
                    let chosen = words("Action", offered.collect(), act.word(), pick);
                    let part = |part| TreeField::Act(at, part);
                    let mut line = line.push(chosen).push(self.state_input(
                        state,
                        "Row number",
                        part(ActPart::Key),
                    ));
                    if act.count().is_some() {
                        line = line.push(self.state_input(state, "Count", part(ActPart::Count)));
                    }
                    if act.handed().is_some() {
                        line = line
                            .push(self.state_input(state, "Gives row", part(ActPart::Give)))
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
            };
            let delete = action("Delete task", Some(say(TreeMsg::RemoveTask(at))));
            tasks = tasks.push(line.push(delete).wrap());
        }
        let add = |label, kind| action(label, Some(say(TreeMsg::AddTask(kind))));
        tasks = tasks.push(
            row![
                add("+  Game task", "game"),
                add("+  Wait", "wait"),
                add("+  Action", "do"),
                add("+  Dialogue", "talk"),
            ]
            .spacing(6),
        );
        tasks.into()
    }
}
