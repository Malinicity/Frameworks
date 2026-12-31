//! The panel of a state tree: its states as an outline, and the tasks and
//! rules of the chosen one.

use crate::dropdown::pick_list;
use crate::studio::contents::{Msg, TreeMsg};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{checkbox, column, container, row, scrollable, text, text_input};
use iced::{Element, Fill, FillPortion, Padding};
use std::fmt;
use visual::graph::SymbolId;
use visual::semantic::{
    Content, PRIORITIES, REMOVED, RulePriority, StateTree, TAG_ASKS, TreeField, TreeRule,
    TreeState, TreeValue, TreeWhen,
};

mod choice;
mod compares;
mod link;
mod scope;
mod tasks;
mod variables;

const INDENT: f32 = 16.0;
pub(super) const WIDE: u32 = 220;
const NARROW: u32 = 130;

/// What a rule does when its target is active already.
const OVER: &str = "skip";
const AGAIN: &str = "enter again";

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

/// What a picker shows as chosen: the entry at `at`, or else that what was
/// there was removed, which is shown and never offered.
fn held_at(offered: &[Named], at: u16, lost: &str) -> Option<Named> {
    if at == REMOVED {
        let id = SymbolId::new(0);
        let name = lost.into();
        return Some(Named { at, id, name });
    }
    offered.iter().find(|held| held.at == at).cloned()
}

/// The entry a rule's picker shows as chosen.
fn target_now(targets: &[Named], to: u16) -> Option<Named> {
    held_at(targets, to, "Removed state")
}

/// The name of a state in the outline, after its marks: where a debug run
/// stops, and that it points at something removed.
fn outline_name(state: &TreeState) -> String {
    let off = state.trigger.as_ref().is_some_and(|held| held.off);
    let stop = match state.breakpoint {
        true if off => "○ ",
        true => "● ",
        false => "",
    };
    let lost = state.lost_target() || state.lost_variable();
    let broken = if lost { "! " } else { "" };
    [stop, broken, &state.name].concat()
}

pub(super) const fn say(message: TreeMsg) -> Message {
    Message::Content(Msg::Tree(message))
}

fn muted<'a>(content: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    text(content).size(11).color(theme::colors().muted).into()
}

pub(super) fn labelled<'a>(label: &'a str, control: Element<'a, Message>) -> Element<'a, Message> {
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
        let commands = uniform([
            action("+  Child state", Some(say(TreeMsg::AddState))),
            action("Delete state", below(TreeMsg::Remove)),
            action("Move up", below(TreeMsg::Shift(true))),
            action("Move down", below(TreeMsg::Shift(false))),
        ]);
        let toolbar = column![commands, muted("The first child the actor meets is entered. Rules are read from the active state up to the root; one to a state already active is skipped unless it enters it again.")]
            .spacing(4)
            .padding([4, 10]);
        let mut outline = column![].spacing(2).padding([4, 10]);
        for (at, state) in tree.states.iter().enumerate() {
            let levels = u16::try_from(tree.depth(at).saturating_sub(1));
            let indent = levels.map_or(0.0, f32::from) * INDENT;
            let style = if at == open {
                theme::selected
            } else {
                theme::raised
            };
            let chosen = crate::access::button(text(outline_name(state)).size(12))
                .padding(Padding {
                    top: 4.0,
                    right: 8.0,
                    bottom: 4.0,
                    left: 8.0 + indent,
                })
                .width(Fill)
                .style(style)
                .on_press(say(TreeMsg::Open(at)));
            outline = outline.push(chosen);
        }
        let fields: Element<'_, Message> = match tree.states.get(open) {
            Some(state) => self.state_fields(tree, state),
            None => muted("Choose a state."),
        };
        let body = row![
            scrollable(outline).height(Fill).width(FillPortion(1)),
            scrollable(fields).height(Fill).width(FillPortion(3)),
        ];
        column![toolbar, self.refusal_line(), body].into()
    }

    /// The declarations of one kind, to choose the one a task runs.
    fn runnable(&self, kind: impl Fn(&Content) -> bool) -> Vec<Named> {
        let symbols = self
            .workspace
            .document()
            .map(|held| held.authoring().symbols());
        let contents = symbols.iter().flat_map(|held| held.contents.iter());
        let named = contents.filter(|held| kind(held)).map(|held| Named {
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
        labelled(label, self.state_field(state, label, part))
    }

    /// The field alone, named `label` for whoever cannot see what is above it.
    pub(super) fn state_field<'a>(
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
        crate::access::field(label, input)
    }

    /// Whether the actor needs all, any or none of the tags.
    fn state_matching<'a>(&self, state: &TreeState) -> Element<'a, Message> {
        let pick = |word| say(TreeMsg::Set(TreeField::Matching, word));
        words("Match", TAG_ASKS.to_vec(), state.matching.word(), pick)
    }

    fn state_fields<'a>(&'a self, tree: &StateTree, state: &TreeState) -> Element<'a, Message> {
        let mut fields = column![
            row![
                self.state_input(state, "Name", TreeField::Name),
                self.state_input(state, "Needs tags", TreeField::Requires),
                self.state_matching(state),
                self.state_input(state, "Holds tags", TreeField::Tags),
                self.state_input(state, "Holds effects", TreeField::Effects),
            ]
            .spacing(8)
            .wrap(),
        ]
        .spacing(8)
        .padding([4, 10]);
        fields = fields.push(self.state_asks(state));
        fields = fields.push(self.state_needs(tree, state));
        fields = fields.push(self.state_compares(tree, state));
        fields = fields.push(self.state_choice(tree, self.contents.tree.open, state));
        fields = fields.push(self.state_runs(tree, self.contents.tree.open, state));
        let stop = state.breakpoint;
        let stops = checkbox(stop)
            .label("Stop here when entered")
            .size(14)
            .text_size(11)
            .on_toggle(|stop| say(TreeMsg::Breakpoint(stop)));
        let taken = Some(say(TreeMsg::Breakpoint(!stop)));
        fields = fields.push(crate::access::check("Breakpoint", stop, taken, stops));
        let dialogues = self.runnable(|held| held.dialogue().is_some());
        let queries = self.runnable(|held| held.query().is_some());
        fields = fields.push(self.state_tasks(tree, state, &dialogues, &queries));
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
            if let Some(said) = scope::changed(tree, self.contents.tree.open, rule) {
                fields = fields.push(muted(said));
            }
        }
        fields = fields.push(action("+  Rule", Some(say(TreeMsg::AddRule))));
        fields = fields.push(self.tree_variables(tree));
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
            TreeWhen::After(_) | TreeWhen::AfterCell(_) => Some("Seconds"),
            TreeWhen::Event(_) => Some("Event"),
            TreeWhen::Tick | TreeWhen::Succeeded | TreeWhen::Failed | TreeWhen::Now => None,
        };
        if let Some(label) = value {
            line = line.push(self.state_input(state, label, TreeField::Value(at)));
        }
        let now = target_now(targets, rule.to);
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
        let now = if rule.reselect { AGAIN } else { OVER };
        let pick = move |word| say(TreeMsg::Reselect(at, word == AGAIN));
        line = line.push(words("If active", vec![OVER, AGAIN], now, pick));
        let up = (at > 0).then(|| say(TreeMsg::ShiftRule(at, true)));
        let down = (at + 1 < state.rules.len()).then(|| say(TreeMsg::ShiftRule(at, false)));
        let delete = action("Delete rule", Some(say(TreeMsg::RemoveRule(at))));
        let tools = uniform([action("Move up", up), action("Move down", down), delete]);
        line.push(tools).wrap().into()
    }
}

#[cfg(test)]
mod tests;
