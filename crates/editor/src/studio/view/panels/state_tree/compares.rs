//! The further conditions of a state on its variables, folded in order after
//! the one it needs.

use super::variables::{can_be_needed, offered, variable_picker};
use super::{say, words};
use crate::studio::contents::TreeMsg;
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::{column, row};
use visual::semantic::{Compare, StateTree, TreeField, TreeState};

const AND: &str = "and";
const OR: &str = "or";

/// The comparisons, as the panel says them.
const COMPARED: [(&str, Compare); 6] = [
    ("at least", Compare::AtLeast),
    ("more than", Compare::More),
    ("at most", Compare::AtMost),
    ("less than", Compare::Less),
    ("equal to", Compare::Equal),
    ("other than", Compare::Different),
];

impl Studio {
    pub(super) fn state_compares<'a>(
        &'a self,
        tree: &StateTree,
        state: &TreeState,
    ) -> Element<'a, Message> {
        let choices = offered(tree, false, can_be_needed);
        // Those on a removed variable are shown with none left to choose.
        if choices.is_empty() && state.compares.is_empty() {
            return column![].into();
        }
        let mut lines = column![].spacing(8);
        for (at, held) in state.compares.iter().enumerate() {
            let mut line = row![].spacing(8).align_y(iced::alignment::Vertical::Bottom);
            // The first of all has nothing to be joined to.
            if at > 0 || state.needs.is_some() {
                let join = move |word| say(TreeMsg::CompareJoin(at, word == OR));
                let now = if held.or { OR } else { AND };
                line = line.push(words("Join", vec![AND, OR], now, join));
            }
            let variable = held.variable;
            let pick = move |to: Option<u16>| {
                let to = match to {
                    Some(to) => to,
                    None => variable,
                };
                say(TreeMsg::CompareVariable(at, to))
            };
            line = line.push(variable_picker(
                "Compares variable",
                choices.clone(),
                Some(variable),
                pick,
            ));
            let found = COMPARED.iter().find(|(_, op)| *op == held.op);
            let now = found.map_or("at least", |(word, _)| word);
            let kept = held.op;
            let compare = move |word: &'static str| {
                let found = COMPARED.iter().find(|(held, _)| *held == word);
                say(TreeMsg::CompareOp(at, found.map_or(kept, |(_, op)| *op)))
            };
            let offered = COMPARED.iter().map(|(word, _)| *word).collect();
            line = line.push(words("Is", offered, now, compare));
            let value = TreeField::Compared(at);
            line = line.push(self.state_input(state, "Number or @cell", value));
            let delete = Some(say(TreeMsg::RemoveCompare(at)));
            lines = lines.push(line.push(action("Delete condition", delete)).wrap());
        }
        let first = choices
            .first()
            .map(|held| say(TreeMsg::AddCompare(held.at)));
        lines.push(action("+  Condition", first)).into()
    }
}
