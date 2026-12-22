//! Declarations in the Explorer, the Palette and the Inspector.

mod classes;
mod collections;
mod contents;
mod deprecation;
mod document;
mod exported;
mod forms;
mod imported;
mod lists;
mod natives;
mod remote;
mod services;
pub(super) use forms::{Choice, chooser};
pub(in crate::studio) use lists::value_kinds;
mod signature;
mod types;

use super::{answers, catalog_item, contains_ascii, property, section};
use crate::studio::declare::Act;
use crate::studio::navigate::Nav;
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{checkbox, column, container, row, space, text, text_input};
use iced::{Element, Fill, Padding};
use visual::graph::{Kind, Node, SymbolId};

const INDENT: f32 = 20.0;

fn act(act: Act) -> Message {
    Message::Declare(act)
}

fn indented<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding(Padding {
            left: INDENT,
            ..Padding::default()
        })
        .into()
}

fn muted(content: &str) -> Element<'_, Message> {
    text(content).size(12).color(theme::colors().muted).into()
}

fn labelled(first: &str, second: &str) -> String {
    let mut label = String::with_capacity(first.len() + second.len());
    label.push_str(first);
    label.push_str(second);
    label
}

fn field<'a>(name: &'a str, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row![
        text(name).size(12).color(theme::colors().muted),
        space::horizontal(),
        content.into()
    ]
    .spacing(10)
    .align_y(iced::alignment::Vertical::Center)
    .into()
}

/// The function whose body is in front, if the graph in front is one.
fn owner(studio: &Studio) -> Option<SymbolId> {
    let document = studio.workspace.document()?;
    let symbols = document.authoring().symbols();
    let home = symbols.home(studio.workspace.active.graph());
    Some(symbols.function_of(home)?.id)
}

impl Studio {
    fn name_field(&self) -> Element<'_, Message> {
        field(
            "Name",
            crate::access::field(
                "Name",
                text_input("Name", &self.declarations.name)
                    .id(crate::studio::keys::NAME_ID)
                    .on_input(|value| act(Act::Name(value)))
                    .on_submit(act(Act::CommitName))
                    .padding([6, 8])
                    .size(12)
                    .width(190),
            ),
        )
    }

    fn declaration_error(&self) -> Element<'_, Message> {
        match self.declarations.error {
            Some(error) => text(error).size(12).color(theme::colors().red).into(),
            None => space::vertical().height(0).into(),
        }
    }

    fn common_actions(&self, id: SymbolId) -> Element<'_, Message> {
        row![
            action("Find references", Some(act(Act::References(id)))),
            action("Uses in the project", Some(Message::Nav(Nav::Uses(id)))),
            action("Rename in the project…", Some(Message::Nav(Nav::Rename))),
            action("Duplicate", Some(act(Act::Duplicate(id)))),
            action("Delete", Some(act(Act::Delete(id)))),
        ]
        .spacing(6)
        .wrap()
        .into()
    }

    /// What the Inspector adds for a node that holds a constant or refers to
    /// a declaration.
    pub(super) fn node_declaration<'a>(&'a self, node: &'a Node) -> Element<'a, Message> {
        if let Some(literal) = node.literal() {
            let value: Element<'a, Message> = match literal {
                visual::graph::Literal::Boolean(value) => crate::access::check(
                    "Value",
                    *value,
                    Some(act(Act::NodeFlag(!*value))),
                    checkbox(*value)
                        .on_toggle(|flag| act(Act::NodeFlag(flag)))
                        .size(14),
                ),
                _ => crate::access::field(
                    "Value",
                    text_input(
                        types::hint(literal.data_type()),
                        &self.declarations.node_value,
                    )
                    .on_input(|value| act(Act::NodeValue(value)))
                    .on_submit(act(Act::CommitNodeValue))
                    .padding([6, 8])
                    .size(12)
                    .width(168),
                ),
            };
            return column![
                field("Value", value),
                self.action_choice(node),
                self.declaration_error()
            ]
            .spacing(6)
            .into();
        }
        let instead = visual::authoring::replacements(node.kind());
        if !instead.is_empty() {
            let mut choices = row![].spacing(6);
            for kind in instead {
                let replace = Some(act(Act::Stand(node.id(), *kind)));
                choices = choices.push(action(kind.title(), replace));
            }
            return column![
                text("This node is of the first catalog and is not compiled. Replace it with:")
                    .size(12)
                    .color(theme::colors().muted),
                choices.width(Fill).wrap(),
            ]
            .spacing(6)
            .into();
        }
        match node.kind().mentions().next() {
            Some(id) => {
                let recombine = matches!(node.kind(), Kind::Make(_) | Kind::Break(_));
                let mut actions = row![
                    action("Go to definition", Some(act(Act::Definition))),
                    action("Find references", Some(act(Act::References(id)))),
                ]
                .spacing(6);
                if recombine {
                    actions = actions.push(action("Recombine", Some(act(Act::Recombine))));
                }
                if matches!(node.kind(), Kind::Expand(_)) {
                    actions = actions.push(action("Expand", Some(act(Act::Expand))));
                }
                actions.width(Fill).wrap().into()
            }
            None => space::vertical().height(0).into(),
        }
    }
}

pub(super) fn flat_owned(
    label: String,
    message: Message,
    selected: bool,
    grab: Option<Message>,
) -> Element<'static, Message> {
    let row = crate::access::button(text(label).size(12));
    let row = match grab {
        Some(grab) => row.on_grab(grab),
        None => row,
    };
    row.padding([6, 8])
        .width(Fill)
        .style(if selected {
            theme::selected
        } else {
            theme::flat
        })
        .on_press(message)
        .into()
}
