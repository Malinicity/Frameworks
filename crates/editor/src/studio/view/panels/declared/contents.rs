//! The Inspector of a table, which edits the row chosen in its panel, and of a
//! timeline. Rows and keys have panels of their own.

use super::{act, field, muted, section, types, wide};
use crate::dropdown::pick_list;
use crate::studio::contents::{Msg, RowMsg, RowPart};
use crate::studio::declare::Act;
use crate::studio::view::action;
use crate::studio::{DockTab, Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{checkbox, column, text, text_input};
use iced::{Element, Fill};
use visual::graph::{Kind, Literal, SymbolId};
use visual::semantic::{Content, Held, Port, Row, Symbols, Table, Timeline};

/// A cell that names a graph of the project, or nothing, and how nothing reads.
#[derive(Clone, Eq, PartialEq)]
struct Named(String, &'static str);

impl std::fmt::Display for Named {
    fn fmt(&self, shown: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        shown.write_str(if self.0.is_empty() { self.1 } else { &self.0 })
    }
}

const NO_FIELDS: &str = "Its structure has no fields. Add them there first.";
const DECLARED: &str =
    "A value in a muted tone is the one the structure declares, and changes with it.";

const fn say(message: RowMsg) -> Message {
    Message::Content(Msg::Rows(message))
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
            Held::Dialogue(_) => self.dialogue_form(content),
            Held::StateTree(_) => self.tree_form(content),
            Held::Query(_) => self.query_form(content),
            Held::Widget(_) => self.widget_form(content),
            Held::Animation(_) => self.machine_form(content),
        })
    }

    fn machine_form<'a>(&'a self, content: &'a Content) -> Element<'a, Message> {
        let form = column![
            section("State machine"),
            self.name_field(),
            wide(action(
                "Open panel",
                Some(Message::Dock(DockTab::Animation))
            )),
            muted(
                "Its states and transitions are in the panel below the graph. The compiler builds an AnimationTree of them; its parameters are variables of the class."
            ),
        ];
        self.finish(form, content.id)
    }

    fn widget_form<'a>(&'a self, content: &'a Content) -> Element<'a, Message> {
        let form = column![
            section("Widget"),
            self.name_field(),
            wide(action("Open panel", Some(Message::Dock(DockTab::Widget)))),
            muted("Its controls and their properties are in the panel below the graph."),
        ];
        self.finish(form, content.id)
    }

    fn dialogue_form<'a>(&'a self, content: &'a Content) -> Element<'a, Message> {
        let form = column![
            section("Dialogue"),
            self.name_field(),
            wide(action("Open panel", Some(Message::Dock(DockTab::Dialogue)))),
            muted(
                "Its beats are in the panel below the graph. The compiler writes it as a state machine of the dialogue core."
            ),
        ];
        self.finish(form, content.id)
    }

    fn tree_form<'a>(&'a self, content: &'a Content) -> Element<'a, Message> {
        let form = column![
            section("State tree"),
            self.name_field(),
            wide(action(
                "Open panel",
                Some(Message::Dock(DockTab::StateTree))
            )),
            muted(
                "Its states are in the panel below the graph. The compiler writes it as Rust of the state tree runtime; a StateTreeRunner node runs it by this name."
            ),
        ];
        self.finish(form, content.id)
    }

    fn query_form<'a>(&'a self, content: &'a Content) -> Element<'a, Message> {
        let form = column![
            section("Spatial query"),
            self.name_field(),
            wide(action("Open panel", Some(Message::Dock(DockTab::Query)))),
            muted(
                "Its points and tests are in the panel below the graph. A state of a state tree runs it, and the StateTreeRunner gives its places by this name."
            ),
        ];
        self.finish(form, content.id)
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
            section("Timeline"),
            self.name_field(),
            field("Belongs to", text(owner).size(12)),
            uniform([
                action("Open panel", Some(Message::Dock(DockTab::Timeline))),
                action("Add node", Some(place)),
            ])
            .fill(),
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
            section("Table"),
            self.name_field(),
            field("Rows of", text(of).size(12)),
            wide(action("Open structure", Some(act(Act::Select(table.of))))),
            uniform([
                action("Add Get Row", place(Kind::Row(content.id))),
                action("Add Row Names", place(Kind::Rows(content.id))),
            ])
            .fill(),
            section("Row editor"),
        ];
        if fields.is_empty() {
            form = form.push(muted(NO_FIELDS));
        }
        let authoring = self.authoring();
        if authoring.is_some_and(|held| held.lacks_fields(table.of)) {
            let add = Some(say(RowMsg::Complete));
            form = form.push(wide(action("+  Missing columns", add)));
        }
        let state = &self.contents.rows;
        let open = state.open.and_then(|at| table.rows.get(at));
        form = match open {
            Some(held) => form.push(self.row_form(symbols, of, fields, held)),
            None => form
                .push(muted("Choose a row in the Data Table panel."))
                .push(wide(action(
                    "Open panel",
                    Some(Message::Dock(DockTab::Table)),
                ))),
        };
        self.finish(form, content.id)
    }

    fn row_form<'a>(
        &'a self,
        symbols: &'a Symbols,
        of: &str,
        fields: &'a [Port],
        held: &'a Row,
    ) -> Element<'a, Message> {
        let state = &self.contents.rows;
        let input = |part: RowPart, hint: &'a str, name: &'a str, shown: String| {
            let input = text_input(hint, &shown)
                .on_input(move |text| say(RowMsg::Type(part, text)))
                .on_submit(say(RowMsg::Commit(part)))
                .padding([6, 8])
                .size(12)
                .width(Fill);
            (name, input)
        };
        let name = state.text(RowPart::Name, || held.name.to_string());
        let (label, name) = input(RowPart::Name, "Name", "Row name", name);
        let mut form = column![field("Name", crate::access::field(label, name))].spacing(6);
        for port in fields {
            let own = held.own(port.id).is_some();
            let value = held.cell(port);
            let id = port.id;
            let offered = self.named_in(of, &port.name);
            let offered = offered.or_else(|| linked_rows(symbols, of, id));
            let control: Element<'a, Message> = match (value, offered) {
                (Literal::Text(said), Some(offered)) => name_cell(&port.name, id, said, offered),
                (Literal::Boolean(is), _) => {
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
            let reset = reset.map(wide);
            form = form.push(field(&port.name, column![control, reset].spacing(4)));
        }
        form.push(text(DECLARED).size(11).color(theme::colors().muted))
            .padding([4, 0])
            .width(Fill)
            .into()
    }
}

/// The rows the linked field `field` of the structure `of` chooses among; none
/// where it is not linked or its table has no rows here, and the cell is typed.
fn linked_rows(
    symbols: &Symbols,
    of: &str,
    field: SymbolId,
) -> Option<(Vec<String>, &'static str)> {
    let structure = symbols.structures.iter().find(|held| *held.name == *of)?;
    let target = structure.linked(field)?;
    let tables = symbols.contents.iter().filter_map(Content::table);
    let rows = tables.filter(|table| table.of == target);
    let names = rows.flat_map(|table| &table.rows);
    let names: Vec<String> = names.map(|row| row.name.to_string()).collect();
    (!names.is_empty()).then_some((names, "No row"))
}

/// The choice of a name a cell takes. What the cell says stays offered when no
/// open document declares it.
fn name_cell<'a>(
    name: &'a str,
    field: SymbolId,
    said: &str,
    (mut names, none): (Vec<String>, &'static str),
) -> Element<'a, Message> {
    if !said.is_empty() && !names.iter().any(|held| held == said) {
        names.push(String::from(said));
    }
    let empty = std::iter::once(String::new());
    let offered: Vec<Named> = empty.chain(names).map(|held| Named(held, none)).collect();
    let current = Some(Named(String::from(said), none));
    let pick = move |chosen: Named| say(RowMsg::Pick(field, chosen.0));
    let list = pick_list(offered.clone(), current.clone(), pick);
    crate::access::choice(name, offered, current, pick, list.text_size(12).width(Fill))
}
