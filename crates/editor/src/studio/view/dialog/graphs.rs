//! The name form and the deletion question of a graph.

use super::{
    Buttons, NARROW, WIDE, answers, card, category, closes, field, file, message_text, primary,
    secondary, split,
};
use crate::studio::files::{Action, Control, GRAPH_FIELD_ID, NameForm, NameTarget, Offers};
use crate::studio::{GraphTab, Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use visual::semantic::Symbols;

pub(super) fn name_form(form: &NameForm) -> Element<'_, Message> {
    let (title, group, what, accept) = match form.target() {
        NameTarget::New { .. } => ("New graph", "Graph", "Graph name", "Create"),
        NameTarget::Rename(_) => ("Rename graph", "Graph", "Graph name", "Rename"),
        NameTarget::Mark(..) => ("Add bookmark", "Bookmark", "Bookmark name", "Add"),
        NameTarget::Renamed(_) => ("Rename bookmark", "Bookmark", "Bookmark name", "Rename"),
    };
    let input = crate::access::field(
        what,
        text_input(what, form.name())
            .id(GRAPH_FIELD_ID)
            .size(13)
            .padding(8)
            .on_input(|value| file(Action::Name(value)))
            .on_submit(file(Action::Submit)),
    );
    let mut body = column![category(group), field(what, input)].spacing(12);
    if let Some(error) = form.error() {
        body = body.push(text(error).size(12).color(theme::colors().red));
    }
    let bar = answers([
        primary(accept, Some(file(Action::Submit))),
        secondary("Cancel", closes()),
    ]);
    card(title, closes(), body, bar, NARROW)
}

pub(super) fn connections(list: &Offers, buttons: Buttons) -> Element<'_, Message> {
    let mut choices = column![].spacing(6).width(Fill);
    for (index, offer) in list.offers().iter().enumerate() {
        let choice = buttons.secondary(offer.label(), Control::Connect(index));
        choices = choices.push(uniform([choice]).fill());
    }
    card(
        "Connect pins",
        closes(),
        container(scrollable(choices).width(Fill)).max_height(super::LIST_HEIGHT + 40),
        answers([buttons.secondary("Cancel", Control::Cancel)]),
        NARROW,
    )
}

impl Studio {
    pub(super) fn deletion(&self, tab: GraphTab, buttons: Buttons) -> Element<'_, Message> {
        card(
            "Delete graph?",
            closes(),
            column![
                text(self.workspace.label(tab)).size(14).color(theme::colors().accent),
                message_text(
                    "The graph and everything in it leave the document. Undo restores them until the document is closed."
                ),
            ]
            .spacing(12),
            split(
                buttons.secondary("Delete graph", Control::Confirm),
                [buttons.primary("Cancel", Control::Cancel)],
            ),
            NARROW,
        )
    }
}

/// Most values of tables that are listed one by one.
const CELLS: usize = 200;

pub(super) fn impact<'a>(
    (plan, symbols): (&'a visual::authoring::Plan, Option<&Symbols>),
    buttons: Buttons,
) -> Element<'a, Message> {
    let impact = plan.impact();
    let mut removed = column![].spacing(4);
    for (count, what) in [
        (impact.graphs, "Function and macro graphs removed"),
        (impact.body_nodes, "Nodes inside those graphs"),
        (impact.locals, "Local variables removed"),
        (impact.nodes, "Nodes removed from other places"),
        (impact.links, "Connections removed"),
        (impact.values, "Stored values that lose a part"),
        (impact.members, "Class members removed"),
        (impact.overrides, "Overrides released"),
        (impact.types, "Uses left with a missing type"),
    ] {
        if count > 0 {
            removed = removed.push(
                row![
                    text(what).size(13),
                    space::horizontal(),
                    text(count).size(13).color(theme::colors().red),
                ]
                .width(280),
            );
        }
    }
    let mut cells = column![].spacing(2);
    for cell in plan.cells().iter().take(CELLS) {
        let place = [&cell.table, " · ", &cell.row, " · ", &cell.field].concat();
        let value = symbols.map(|symbols| symbols.value_text(&cell.value));
        cells = cells.push(
            row![
                text(place).size(11),
                space::horizontal(),
                text(value.into_iter().collect::<String>())
                    .size(11)
                    .color(theme::colors().muted),
            ]
            .spacing(10)
            .padding([0, 10]),
        );
    }
    if let Some(more) = plan
        .cells()
        .len()
        .checked_sub(CELLS)
        .filter(|more| *more > 0)
    {
        let more = [&more.to_string(), " more"].concat();
        cells = cells.push(text(more).size(11));
    }
    let cells = (!plan.cells().is_empty()).then(|| {
        column![
            text("Values of tables that are lost").size(13),
            container(scrollable(cells)).max_height(super::LIST_HEIGHT / 2),
        ]
        .spacing(4)
    });
    card(
        "Apply this change?",
        closes(),
        column![
            message_text(
                "This change removes parts of the document that depend on the declaration. It is one step in history, so Ctrl+Z restores all of it."
            ),
            removed,
            cells,
        ]
        .spacing(12),
        split(
            buttons.secondary("Apply and remove", Control::Confirm),
            [buttons.primary("Cancel", Control::Cancel)],
        ),
        WIDE,
    )
}
