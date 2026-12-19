//! The Inspector of a table, with the fields of one row at a time, and of a
//! timeline, whose keys have a panel of their own.

use super::{act, field, muted, section, types};
use crate::studio::contents::{Msg, RowMsg, RowPart, SHOWN};
use crate::studio::declare::Act;
use crate::studio::view::action;
use crate::studio::{DockTab, Message, Studio};
use crate::theme;
use iced::widget::{checkbox, column, row, space, text, text_input};
use iced::{Element, Fill};
use visual::graph::{Kind, Literal, SymbolId};
use visual::semantic::{Content, Held, Port, Row, Symbols, Table, Timeline};

const NO_FIELDS: &str = "Its structure has no fields. Add them there first.";
const DECLARED: &str =
    "A value in a muted tone is the one the structure declares, and changes with it.";

const fn say(message: RowMsg) -> Message {
    Message::Content(Msg::Rows(message))
}

fn contains(name: &str, filter: &str) -> bool {
    filter.is_empty() || name.to_lowercase().contains(filter)
}

impl Studio {
    /// The Inspector form of a table or a timeline.
    pub(super) fn content_form<'a>(
        &'a self,
        symbols: &'a Symbols,
        id: SymbolId,
    ) -> Option<Element<'a, Message>> {
        let content = symbols.content(id)?;
        Some(match &content.what {
            Held::Table(table) => self.table_form(symbols, content, table),
            Held::Timeline(timeline) => self.timeline_form(symbols, content, timeline),
        })
    }

    fn timeline_form<'a>(
        &'a self,
        symbols: &'a Symbols,
        content: &'a Content,
        held: &'a Timeline,
    ) -> Element<'a, Message> {
        let owner = symbols.class(held.owner).map_or("", |class| &*class.name);
        let place = act(Act::Place(Kind::Timeline(content.id)));
        let form = column![
            section("⌄  Timeline"),
            self.name_field(),
            super::property("Belongs to", owner),
            row![
                action("Open panel", Some(Message::Dock(DockTab::Timeline))),
                action("Add node", Some(place)),
            ]
            .spacing(6)
            .wrap(),
            muted("Its length, tracks and keys are in the panel below the graph."),
        ];
        self.finish(form, content.id)
    }

    fn table_form<'a>(
        &'a self,
        symbols: &'a Symbols,
        content: &'a Content,
        table: &'a Table,
    ) -> Element<'a, Message> {
        let structure = symbols.structure(table.of);
        let of = structure.map_or("", |held| &*held.name);
        let fields = structure.map_or(&[][..], |held| held.fields.as_slice());
        let place = |kind| Some(act(Act::Place(kind)));
        let mut form = column![
            section("⌄  Table"),
            self.name_field(),
            row![
                super::property("Rows of", of),
                action("Open structure", Some(act(Act::Select(table.of)))),
            ]
            .spacing(6),
            row![
                action("Add Get Row", place(Kind::Row(content.id))),
                action("Add Row Names", place(Kind::Rows(content.id))),
            ]
            .spacing(6)
            .wrap(),
            section("⌄  Rows"),
            row![
                action("+  New row", Some(say(RowMsg::Add))),
                action("Import CSV…", Some(say(RowMsg::Import))),
            ]
            .spacing(6)
            .wrap(),
        ];
        if fields.is_empty() {
            form = form.push(muted(NO_FIELDS));
        }
        let state = &self.contents.rows;
        if table.rows.len() > 1 {
            form = form.push(crate::access::field(
                "Find a row",
                text_input("Find a row", &state.filter)
                    .on_input(|text| say(RowMsg::Filter(text)))
                    .padding([6, 8])
                    .size(12),
            ));
        }
        let filter = state.filter.trim().to_lowercase();
        let found = table.rows.iter().enumerate();
        let mut found = found.filter(|(_, row)| contains(&row.name, &filter));
        let mut rows = column![].spacing(2);
        for (at, held) in found.by_ref().take(SHOWN) {
            let open = state.open == Some(at);
            let label = String::from(&*held.name);
            rows = rows.push(super::flat_owned(label, say(RowMsg::Open(at)), open));
            if open {
                rows = rows.push(self.row_form(symbols, fields, held, at > 0));
            }
        }
        let more = found.count();
        if more > 0 {
            let more = [&more.to_string(), " more · type part of a name"].concat();
            rows = rows.push(text(more).size(11).color(theme::colors().muted));
        }
        if table.rows.is_empty() {
            rows = rows.push(muted("No rows yet"));
        }
        self.finish(form.push(rows), content.id)
    }

    fn row_form<'a>(
        &'a self,
        symbols: &'a Symbols,
        fields: &'a [Port],
        held: &'a Row,
        raise: bool,
    ) -> Element<'a, Message> {
        let state = &self.contents.rows;
        let input = |part: RowPart, hint: &'a str, name: &'a str, shown: String| {
            let input = text_input(hint, &shown)
                .on_input(move |text| say(RowMsg::Type(part, text)))
                .on_submit(say(RowMsg::Commit(part)))
                .padding([6, 8])
                .size(12)
                .width(150);
            (name, input)
        };
        let name = state.text(RowPart::Name, || held.name.to_string());
        let (label, name) = input(RowPart::Name, "Name", "Row name", name);
        let mut form = column![field("Name", crate::access::field(label, name))].spacing(6);
        for port in fields {
            let own = held.own(port.id).is_some();
            let value = held.cell(port);
            let id = port.id;
            let control: Element<'a, Message> = match value {
                Literal::Boolean(is) => {
                    let toggle = move |is| say(RowMsg::Flag(id, is));
                    let shown = checkbox(*is).on_toggle(toggle).size(14);
                    crate::access::check(&port.name, *is, Some(toggle(!*is)), shown)
                }
                _ => {
                    let part = RowPart::Cell(id);
                    let shown = state.text(part, || symbols.value_text(value));
                    let hint = types::hint(port.ty());
                    let (label, input) = input(part, hint, &port.name, shown);
                    let tone = if own {
                        theme::colors().text
                    } else {
                        theme::colors().muted
                    };
                    let input = input.style(move |theme, status| {
                        let mut style = iced::widget::text_input::default(theme, status);
                        style.value = tone;
                        style
                    });
                    crate::access::field(label, input)
                }
            };
            let reset = own.then(|| say(RowMsg::Reset(id)));
            let reset = reset.map(|reset| action("↺", Some(reset)).name("Leave as declared"));
            form = form.push(field(
                &port.name,
                row![control, column(reset.map(Element::from))]
                    .spacing(4)
                    .align_y(iced::alignment::Vertical::Center),
            ));
        }
        form.push(text(DECLARED).size(11).color(theme::colors().muted))
            .push(
                row![
                    action("Duplicate row", Some(say(RowMsg::Copy))),
                    action("Move up", raise.then(|| say(RowMsg::Raise))),
                    action("Delete row", Some(say(RowMsg::Remove))),
                    space::horizontal(),
                ]
                .spacing(6)
                .wrap(),
            )
            .padding([4, 10])
            .width(Fill)
            .into()
    }
}
