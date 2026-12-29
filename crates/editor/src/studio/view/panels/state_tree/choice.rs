//! How a state chooses among its children, and what it is worth to its parent.

use super::variables::{offered, variable_picker};
use super::{say, words};
use crate::studio::contents::TreeMsg;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::row;
use visual::semantic::{
    PICKS_OF_CHILD, REMOVED, SCORES, StateTree, TreeField, TreePick, TreeScore, TreeState,
    TreeValue,
};

impl Studio {
    /// The pick of a state with children, and the weight or score of a state
    /// whose parent draws or scores.
    pub(super) fn state_choice<'a>(
        &'a self,
        tree: &StateTree,
        at: usize,
        state: &TreeState,
    ) -> Element<'a, Message> {
        let mut line = row![].spacing(8).align_y(iced::alignment::Vertical::Bottom);
        let parent = |held: &TreeState| held.parent.map(usize::from) == Some(at);
        if tree.states.iter().any(parent) {
            let pick = |word: &'static str| {
                let found = PICKS_OF_CHILD.iter().find(|(held, _)| *held == word);
                let pick = found.map_or(TreePick::Ordered, |(_, pick)| *pick);
                say(TreeMsg::PickChildren(pick))
            };
            let offered = PICKS_OF_CHILD.iter().map(|(word, _)| *word).collect();
            line = line.push(words("Chooses child", offered, state.pick.word(), pick));
        }
        let above = state
            .parent
            .and_then(|above| tree.states.get(usize::from(above)));
        let above = above.map(|above| above.pick);
        if above == Some(TreePick::Weighted) {
            line = line.push(self.state_input(state, "Weight", TreeField::Weight));
        }
        // A score that lost its variable is shown whatever its parent does
        // now: the build refuses it until it is chosen again.
        let lost = state.score == TreeScore::Variable(REMOVED);
        if above == Some(TreePick::Highest) || lost {
            let pick = |word| say(TreeMsg::PickScore(word));
            line = line.push(words(
                "Score from",
                SCORES.to_vec(),
                state.score.word(),
                pick,
            ));
            match &state.score {
                TreeScore::None => {}
                &TreeScore::Variable(variable) => {
                    let numbers = offered(tree, false, TreeValue::is_number);
                    let pick = move |to: Option<u16>| {
                        let to = match to {
                            Some(to) => to,
                            None => variable,
                        };
                        say(TreeMsg::ScoreVariable(to))
                    };
                    line = line.push(variable_picker(
                        "Score variable",
                        numbers,
                        Some(variable),
                        pick,
                    ));
                }
                TreeScore::Attribute(row) => {
                    let stands = Some((("Attribute", 1), row.clone()));
                    let part = TreeField::Scored;
                    line = line.push(self.row_input(state, "Attribute", part, stands));
                }
            }
        }
        line.wrap().into()
    }
}
