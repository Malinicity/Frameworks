//! The panel of a state tree: its states as an outline, and the tasks and
//! rules of the chosen one.

use crate::studio::contents::{Msg, TreeMsg};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{column, container, pick_list, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use std::fmt;
use visual::graph::SymbolId;
use visual::semantic::{
    PRIORITIES, RulePriority, StateTree, TreeField, TreeRule, TreeState, TreeWhen,
};

mod tasks;

const OUTLINE: u32 = 240;
const INDENT: u32 = 16;
pub(super) const WIDE: u32 = 220;
const NARROW: u32 = 130;

/// A state offered as the target of a rule, or a dialogue a task runs, shown by
/// its name.
#[derive(Clone, PartialEq)]
pub(super) struct Named {
    at: u16,
    id: SymbolId,
    name: String,
}

impl fmt::Display for Named {
    fn fmt(&self, shown: &mut fmt::Formatter<'_>) -> fmt::Result {
        shown.write_str(&self.name)
    }
}

pub(super) const fn say(message: TreeMsg) -> Message {
    Message::Content(Msg::Tree(message))
}

fn muted<'a>(content: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    text(content).size(11).color(theme::colors().muted).into()
}

pub(super) fn labelled<'a>(
    label: &'static str,
    control: Element<'a, Message>,
) -> Element<'a, Message> {
    column![muted(label), control].spacing(2).into()
}

/// A list of words, one of them chosen.
pub(super) fn words<'a>(
    label: &'static str,
    offered: Vec<&'static str>,
    now: &'static str,
    pick: impl Fn(&'static str) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let picker = pick_list(offered.clone(), Some(now), pick)
        .text_size(11)
        .width(NARROW);
    let control = crate::access::choice(label, offered, Some(now), pick, picker);
    labelled(label, control)
}

impl Studio {
    pub(in crate::studio) fn state_tree_view(&self) -> Element<'_, Message> {
        let Some(tree) = self.content().and_then(|held| held.state_tree()) else {
            let hint = text("Choose a state tree to see its states.").size(12);
            return container(hint).padding(14).into();
        };
        let open = self.contents.tree.open;
        let below = |message| (open > 0).then(|| say(message));
        let toolbar = row![
            action("+  Child state", Some(say(TreeMsg::AddState))),
            action("Delete state", below(TreeMsg::Remove)),
            action("Move up", below(TreeMsg::Shift(true))),
            action("Move down", below(TreeMsg::Shift(false))),
            space::horizontal(),
            muted("The first child whose tag the actor has is entered. Rules are read from the active state up to the root."),
        ]
        .spacing(6)
        .padding([4, 10])
        .align_y(iced::alignment::Vertical::Center);
        let mut outline = column![].spacing(2).padding([4, 10]);
        for (at, state) in tree.states.iter().enumerate() {
            let levels = u32::try_from(tree.depth(at).saturating_sub(1));
            let indent = levels.map_or(0, |levels| levels * INDENT);
            let style = if at == open {
                theme::selected
            } else {
                theme::flat
            };
            let chosen = crate::access::button(text(&*state.name).size(12))
                .padding([4, 8])
                .width(Fill)
                .style(style)
                .on_press(say(TreeMsg::Open(at)));
            outline = outline.push(row![space::horizontal().width(indent), chosen]);
        }
        let fields: Element<'_, Message> = match tree.states.get(open) {
            Some(state) => self.state_fields(tree, state),
            None => muted("Choose a state."),
        };
        column![
            toolbar,
            row![
                scrollable(outline).height(Fill).width(OUTLINE),
                scrollable(fields).height(Fill).width(Fill),
            ]
        ]
        .into()
    }

    /// The dialogues of the document, to choose the one a task runs.
    fn dialogues(&self) -> Vec<Named> {
        let symbols = self
            .workspace
            .document()
            .map(|held| held.authoring().symbols());
        let contents = symbols.iter().flat_map(|held| held.contents.iter());
        let dialogues = contents.filter(|held| held.dialogue().is_some());
        let named = dialogues.map(|held| Named {
            at: 0,
            id: held.id,
            name: held.name.to_string(),
        });
        named.collect()
    }

    pub(super) fn state_input<'a>(
        &'a self,
        state: &TreeState,
        label: &'static str,
        part: TreeField,
    ) -> Element<'a, Message> {
        let shown = self.contents.tree.text(part, state);
        let input = text_input(label, &shown)
            .on_input(move |text| say(TreeMsg::Type(part, text)))
            .on_submit(say(TreeMsg::Commit(part)))
            .padding([4, 8])
            .size(12)
            .width(WIDE);
        labelled(label, crate::access::field(label, input))
    }

    fn state_fields<'a>(&'a self, tree: &StateTree, state: &TreeState) -> Element<'a, Message> {
        let mut fields = column![
            row![
                self.state_input(state, "Name", TreeField::Name),
                self.state_input(state, "Needs tag", TreeField::Requires),
                self.state_input(state, "Holds tags", TreeField::Tags),
            ]
            .spacing(8)
            .wrap(),
        ]
        .spacing(8)
        .padding([4, 10]);
        fields = fields.push(self.state_asks(state));
        fields = fields.push(self.state_tasks(state, &self.dialogues()));
        let targets: Vec<Named> = (0u16..)
            .zip(&tree.states)
            .map(|(at, state)| Named {
                at,
                id: SymbolId::new(0),
                name: state.name.to_string(),
            })
            .collect();
        for (at, rule) in state.rules.iter().enumerate() {
            fields = fields.push(self.rule_row(state, &targets, at, rule));
        }
        fields = fields.push(action("+  Rule", Some(say(TreeMsg::AddRule))));
        if let Some(why) = self.declarations.error {
            fields = fields.push(text(why).size(11).color(theme::colors().red));
        }
        fields.into()
    }

    fn rule_row<'a>(
        &'a self,
        state: &TreeState,
        targets: &[Named],
        at: usize,
        rule: &TreeRule,
    ) -> Element<'a, Message> {
        let pick = move |word| say(TreeMsg::When(at, word));
        let mut line = row![words(
            "When",
            visual::semantic::WHENS.to_vec(),
            rule.when.word(),
            pick
        )]
        .spacing(8)
        .align_y(iced::alignment::Vertical::Bottom);
        let value = match rule.when {
            TreeWhen::After(_) => Some("Seconds"),
            TreeWhen::Event(_) => Some("Event"),
            TreeWhen::Tick | TreeWhen::Succeeded | TreeWhen::Failed => None,
        };
        if let Some(label) = value {
            line = line.push(self.state_input(state, label, TreeField::Value(at)));
        }
        let now = targets.iter().find(|held| held.at == rule.to).cloned();
        let go = move |held: Named| say(TreeMsg::To(at, held.at));
        let picker = pick_list(targets.to_vec(), now.clone(), go)
            .text_size(11)
            .width(NARROW);
        let target = crate::access::choice("Go to", targets.to_vec(), now, go, picker);
        line = line.push(labelled("Go to", target));
        let mut offered = PRIORITIES.iter();
        let now = offered.find(|(_, held)| *held == rule.priority);
        let now = now.map_or("normal", |(word, _)| word);
        let rank = move |word: &'static str| {
            let held = PRIORITIES.iter().find(|(held, _)| *held == word);
            let priority = held.map_or(RulePriority::Normal, |(_, priority)| *priority);
            say(TreeMsg::Priority(at, priority))
        };
        let order = PRIORITIES.iter().map(|(word, _)| *word).collect();
        line = line.push(words("Priority", order, now, rank));
        let delete = action("Delete rule", Some(say(TreeMsg::RemoveRule(at))));
        line.push(delete).wrap().into()
    }
}
