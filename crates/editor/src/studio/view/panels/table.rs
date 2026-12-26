//! The panel of a table: its rows as a grid, one column for each field of the
//! structure. The cells are read here and written in the Inspector, one row at
//! a time, as the Data Table editor of Unreal does with its Row Editor.

use super::dock::{scroll, visible_rows};
use crate::studio::contents::{Msg, RowMsg};
use crate::studio::view::{action, line};
use crate::studio::{DOCK_SCROLL_ID, DockTab, Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, container, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use visual::semantic::{Port, Row, Symbols};

const NAME_WIDTH: f32 = 170.0;
const CELL_WIDTH: f32 = 140.0;
const ROW_HEIGHT: f32 = 24.0;
const STRIDE: u32 = 25;

const fn say(message: RowMsg) -> Message {
    Message::Content(Msg::Rows(message))
}

/// Whether the filter, given in lower case, is in the name of the row or in
/// what one of its cells shows.
fn finds(symbols: &Symbols, fields: &[Port], held: &Row, filter: &str) -> bool {
    let has = |text: &str| text.to_lowercase().contains(filter);
    let shows = |port: &Port| has(&symbols.value_text(held.cell(port)));
    filter.is_empty() || has(&held.name) || fields.iter().any(shows)
}

fn cell<'a>(
    content: impl text::IntoFragment<'a>,
    width: f32,
) -> iced::widget::Container<'a, Message> {
    let content = text(content).size(12).wrapping(text::Wrapping::None);
    container(content).width(width).padding([0, 6]).clip(true)
}

fn grid_row<'a>(
    symbols: &'a Symbols,
    fields: &'a [Port],
    held: &'a Row,
    at: usize,
    open: bool,
) -> Element<'a, Message> {
    let mut cells = row![cell(&*held.name, NAME_WIDTH)];
    for port in fields {
        let own = held.own(port.id).is_some();
        let tone = if own {
            theme::colors().text
        } else {
            theme::colors().muted
        };
        let value = text(symbols.value_text(held.cell(port)))
            .size(12)
            .color(tone)
            .wrapping(text::Wrapping::None);
        cells = cells.push(
            container(value)
                .width(CELL_WIDTH)
                .padding([0, 6])
                .clip(true),
        );
    }
    let style = if open { theme::selected } else { theme::raised };
    let cells = cells
        .height(Fill)
        .align_y(iced::alignment::Vertical::Center);
    crate::access::button(cells)
        .name(&held.name)
        .padding(0)
        .height(ROW_HEIGHT)
        .style(style)
        .on_press(say(RowMsg::Select(at)))
        .into()
}

impl Studio {
    pub(in crate::studio) fn table_view(&self) -> Element<'_, Message> {
        let held = self.content().and_then(|held| held.table());
        let authoring = self.workspace.document().map(|held| held.authoring());
        let Some((table, authoring)) = held.zip(authoring) else {
            let hint = text("Choose a table to see its rows.").size(12);
            return container(hint).padding(14).into();
        };
        let symbols = authoring.symbols();
        let structure = symbols.structure(table.of);
        let fields = structure.map_or(&[][..], |held| held.fields.as_slice());
        let state = &self.contents.rows;
        let count = table.rows.len();
        let open = state.open.filter(|open| *open < count);
        let tools = uniform([
            action("+  New row", Some(say(RowMsg::Add))),
            action("Duplicate", open.map(|_| say(RowMsg::Copy))),
            action("Delete", open.map(|_| say(RowMsg::Remove))),
            action(
                "Move up",
                open.filter(|at| *at > 0).map(|_| say(RowMsg::Raise)),
            ),
            action(
                "Move down",
                open.filter(|at| at + 1 < count).map(|_| say(RowMsg::Lower)),
            ),
            action("Import CSV…", Some(say(RowMsg::Import))),
        ]);
        let toolbar = row![
            // Filling, so that the filter keeps its room and the tools wrap.
            container(tools).width(Fill),
            crate::access::field(
                "Find a row",
                text_input("Find a row", &state.filter)
                    .on_input(|text| say(RowMsg::Filter(text)))
                    .padding([6, 8])
                    .size(12)
                    .width(190),
            ),
        ]
        .spacing(6)
        .padding([4, 10])
        .align_y(iced::alignment::Vertical::Center);
        let mut header = row![cell("Row Name", NAME_WIDTH)];
        for port in fields {
            header = header.push(cell(&*port.name, CELL_WIDTH));
        }
        let filter = state.filter.trim().to_lowercase();
        let found = || {
            let rows = table.rows.iter().enumerate();
            rows.filter(|(_, row)| finds(symbols, fields, row, &filter))
        };
        let shown = found().count();
        let range = visible_rows(shown, self.dock_scroll, STRIDE);
        let mut body = column![].spacing(1);
        if range.start > 0 {
            body = body.push(space::vertical().height((range.start as u32 * STRIDE - 1) as f32));
        }
        for (at, held) in found().skip(range.start).take(range.len()) {
            body = body.push(grid_row(symbols, fields, held, at, open == Some(at)));
        }
        if range.end < shown {
            let rest = (shown - range.end) as u32 * STRIDE - 1;
            body = body.push(space::vertical().height(rest as f32));
        }
        if shown == 0 {
            let why = if count == 0 {
                "No rows yet"
            } else {
                "No row matches"
            };
            body = body.push(container(text(why).size(12)).padding([4, 6]));
        }
        let width = NAME_WIDTH + CELL_WIDTH * fields.len() as f32;
        let body = scrollable(body)
            .id(DOCK_SCROLL_ID)
            .on_scroll(scroll(DockTab::Table, self.workspace.active))
            .height(Fill);
        let grid = column![container(header).padding([3, 0]), line(), body].width(width);
        let across = scrollable(grid)
            .direction(scrollable::Direction::Horizontal(Default::default()))
            .width(Fill)
            .height(Fill);
        column![toolbar, container(across).padding([0, 10])].into()
    }
}

#[cfg(test)]
mod tests;
