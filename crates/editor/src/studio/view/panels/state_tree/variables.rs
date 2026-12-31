//! The variables of a tree, and what a state needs of them.

use super::tasks::{RowAt, chosen_row, rows_of};
use super::{NARROW, Named, TreeValue, WIDE, held_at, labelled, muted, say};
use crate::dropdown::pick_list;
use crate::studio::contents::TreeMsg;
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::{column, row, space, text_input};
use visual::graph::SymbolId;
use visual::semantic::{
    StateTree, TreeField, TreeState, TreeVariable, VARIABLE_KINDS, VariablePart,
};

/// The entry of a picker that chooses no variable.
const NONE: u16 = u16::MAX;

/// The variables of the tree a picker offers, after "none" when it may choose
/// none.
pub(super) fn offered(
    tree: &StateTree,
    none: bool,
    fits: impl Fn(&TreeValue) -> bool,
) -> Vec<Named> {
    let named = |at: u16, name: &str| Named {
        at,
        id: SymbolId::new(0),
        name: name.to_string(),
    };
    let first = none.then(|| named(NONE, "none"));
    let held = (0u16..).zip(&tree.variables);
    let held = held.filter(|(_, variable)| fits(&variable.start));
    first
        .into_iter()
        .chain(held.map(|(at, variable)| named(at, &variable.name)))
        .collect()
}

/// The entry a variable picker shows as chosen. `NONE` and a removed variable
/// are the same number: only the choice of no variable reads as "none".
pub(super) fn variable_now(offered: &[Named], now: Option<u16>) -> Option<Named> {
    match now {
        Some(at) => held_at(offered, at, "Removed variable"),
        None => offered.iter().find(|held| held.at == NONE).cloned(),
    }
}

/// A list of variables, the one at `now` chosen; `pick` hears the place, or
/// nothing for none.
pub(super) fn variable_picker<'a>(
    label: &'a str,
    offered: Vec<Named>,
    now: Option<u16>,
    pick: impl Fn(Option<u16>) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let now = variable_now(&offered, now);
    let go = move |held: Named| pick((held.at != NONE).then_some(held.at));
    let picker = pick_list(offered.clone(), now.clone(), go)
        .placeholder("Choose a variable")
        .text_size(11)
        .width(NARROW);
    let control = crate::access::choice(label, offered, now, go, picker);
    labelled(label, control)
}

/// Whether a state may need it: a place says nothing to compare.
pub(super) fn can_be_needed(value: &TreeValue) -> bool {
    *value != TreeValue::Place
}

/// Whether a task may write it: a number the game is not asked for.
pub(super) fn takes_number(value: &TreeValue) -> bool {
    value.is_number() && !value.is_read()
}

impl Studio {
    /// The variable the state needs to be chosen, and how much of it.
    pub(super) fn state_needs<'a>(
        &'a self,
        tree: &StateTree,
        state: &TreeState,
    ) -> Element<'a, Message> {
        let choices = offered(tree, true, can_be_needed);
        // A removed one is shown even when there is none left to choose.
        if choices.len() < 2 && state.needs.is_none() {
            return column![].into();
        }
        let now = state.needs.map(|need| need.variable);
        let pick = |variable| say(TreeMsg::PickNeeds(variable));
        let mut line = row![variable_picker("Needs variable", choices, now, pick)]
            .spacing(8)
            .align_y(iced::alignment::Vertical::Bottom);
        if state.needs.is_some() {
            line = line.push(self.state_input(state, "At least", TreeField::Needs));
        }
        line.wrap().into()
    }

    fn variable_input<'a>(
        &'a self,
        at: usize,
        part: VariablePart,
        label: &'static str,
        held: &TreeVariable,
    ) -> Element<'a, Message> {
        labelled(label, self.variable_field(at, part, label, held))
    }

    fn variable_field<'a>(
        &'a self,
        at: usize,
        part: VariablePart,
        label: &'static str,
        held: &TreeVariable,
    ) -> Element<'a, Message> {
        let shown = self.contents.tree.variable_text(at, part, held);
        let input = text_input(label, &shown)
            .on_input(move |text| say(TreeMsg::TypeVariable(at, part, text)))
            .on_submit(say(TreeMsg::CommitVariable(at, part)))
            .padding([4, 8])
            .size(12)
            .width(WIDE);
        crate::access::field(label, input)
    }

    /// The row a value of the game is read from, chosen by its name.
    fn source_input<'a>(
        &'a self,
        at: usize,
        part: VariablePart,
        label: &'static str,
        held: &TreeVariable,
    ) -> Element<'a, Message> {
        let source = match (&held.start, part) {
            (TreeValue::Ratio(_, over), VariablePart::Over) => Some(over),
            (
                TreeValue::Attribute(row)
                | TreeValue::Items(row)
                | TreeValue::Ready(row)
                | TreeValue::Ratio(row, _),
                _,
            ) => Some(row),
            _ => None,
        };
        let index = self.project_rows();
        let reads = held.start.rows();
        let rows = reads.map_or_else(Vec::new, |reads| rows_of(&index, reads));
        let chosen = reads.zip(source);
        let now = chosen.and_then(|(reads, held)| chosen_row(&index, reads, &rows, held));
        let pick = move |row: RowAt| say(TreeMsg::PickSource(at, part, row.name));
        let picker = pick_list(rows.clone(), now.clone(), pick)
            .placeholder("no such row")
            .text_size(11)
            .width(WIDE);
        labelled(label, crate::access::choice(label, rows, now, pick, picker))
    }

    /// The place variable a distance is to, chosen by its name.
    fn place_input<'a>(&'a self, at: usize, to: u16, tree: &StateTree) -> Element<'a, Message> {
        let places = tree.variables.iter();
        let places = places.filter(|held| held.start == TreeValue::Place);
        let names: Vec<String> = places.map(|held| held.name.to_string()).collect();
        let now = tree.variables.get(usize::from(to));
        let now = now.map(|held| held.name.to_string());
        let pick = move |name: String| say(TreeMsg::PickSource(at, VariablePart::Start, name));
        let picker = pick_list(names.clone(), now.clone(), pick)
            .placeholder("Choose a place")
            .text_size(11)
            .width(WIDE);
        let control = crate::access::choice("To place", names, now, pick, picker);
        labelled("To place", control)
    }

    /// The local values every run of the tree starts from.
    pub(super) fn tree_variables<'a>(&'a self, tree: &StateTree) -> Element<'a, Message> {
        let mut rows = column![muted(
            "Variables of the tree: a state can need one, a task can write one, a query can leave its place in one. An attribute, ratio, items or ready one is read from the game and never written. A distance one says how far the actor is from a place variable, once something wrote that place. An actor one is named by the game, counts as 1 while it is, and is what an ability can be aimed at."
        )]
        .spacing(8);
        for (at, held) in tree.variables.iter().enumerate() {
            let pick = move |word: &'static str| say(TreeMsg::PickKind(at, word));
            let kind = super::words("Kind", VARIABLE_KINDS.to_vec(), held.start.word(), pick);
            let mut line = row![
                self.variable_input(at, VariablePart::Name, "Variable", held),
                kind,
            ]
            .spacing(8)
            .align_y(iced::alignment::Vertical::Bottom);
            let start = VariablePart::Start;
            line = match &held.start {
                // The place of a field is kept, so the delete buttons stand in line.
                TreeValue::Place | TreeValue::Actor => line.push(space::horizontal().width(WIDE)),
                TreeValue::Distance(to) => line.push(self.place_input(at, *to, tree)),
                TreeValue::Items(_) => line.push(self.source_input(at, start, "Item row", held)),
                TreeValue::Ready(_) => line.push(self.source_input(at, start, "Ability row", held)),
                TreeValue::Attribute(_) => {
                    line.push(self.source_input(at, start, "Attribute row", held))
                }
                TreeValue::Ratio(..) => {
                    let over = VariablePart::Over;
                    line.push(self.source_input(at, start, "Attribute row", held))
                        .push(self.source_input(at, over, "Over row", held))
                }
                _ => line.push(self.variable_input(at, start, "Starts at", held)),
            };
            let delete = action("Delete variable", Some(say(TreeMsg::RemoveVariable(at))));
            rows = rows.push(line.push(delete).wrap());
        }
        rows.push(action("+  Variable", Some(say(TreeMsg::AddVariable))))
            .into()
    }
}
