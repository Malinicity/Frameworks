//! Variables and functions in the Explorer, the Palette and the Inspector.

use super::{catalog_item, contains_ascii, property, section, tree_item};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::symbols::Group;
use crate::studio::view::{action, flat};
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{checkbox, column, container, pick_list, row, space, text, text_input};
mod signature;

use iced::{Element, Fill, Padding};
use visual::authoring::Authoring;
use visual::graph::{DataType, Kind, Node, SymbolId};
use visual::semantic::{Access, Scope, Variable};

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
    let function = symbols.function_of(studio.workspace.active.graph())?;
    Some(function.id)
}

impl Studio {
    fn authoring(&self) -> Option<&Authoring> {
        Some(self.workspace.document()?.authoring())
    }

    /// Variables that the graph in front can use: members, then its locals.
    fn visible_variables(&self) -> impl Iterator<Item = &Variable> {
        let owner = owner(self);
        let symbols = self.authoring().map(Authoring::symbols);
        let variables = symbols.into_iter().flat_map(|symbols| &symbols.variables);
        variables.filter(move |variable| match variable.scope {
            Scope::Member => true,
            Scope::Local(function) => Some(function) == owner,
        })
    }

    pub(super) fn declared_count(&self, group: Group) -> Option<usize> {
        match group {
            Group::Graphs => {
                let documents = self.workspace.documents().iter();
                Some(documents.map(|document| document.graphs().count()).sum())
            }
            Group::Functions => Some(self.authoring()?.symbols().functions.len()),
            Group::Variables => Some(self.visible_variables().count()),
            Group::Signals | Group::Types | Group::Modules => None,
        }
    }

    /// The rows under one heading of the Explorer other than Graphs.
    pub(super) fn declared_entries(&self, group: Group) -> Element<'_, Message> {
        let mut rows = column![].spacing(1);
        let selected = self.declarations.selected();
        match group {
            Group::Functions => {
                let Some(authoring) = self.authoring() else {
                    return rows.into();
                };
                for function in &authoring.symbols().functions {
                    let Some(name) = authoring.name(function.graph) else {
                        continue;
                    };
                    if contains_ascii(name, &self.search) {
                        rows = rows.push(indented(tree_item(
                            name,
                            super::glyph(group),
                            theme::colors().accent,
                            act(Act::Select(function.id)),
                            selected == Some(function.id),
                        )));
                    }
                }
                rows = rows.push(indented(flat(
                    "+  New function",
                    Some(act(Act::Create(NewSymbol::Function))),
                    false,
                )));
            }
            Group::Variables => {
                for variable in self.visible_variables() {
                    if !contains_ascii(&variable.name, &self.search) {
                        continue;
                    }
                    let mut label = labelled(&variable.name, " : ");
                    label.push_str(variable.ty().label());
                    if variable.scope != Scope::Member {
                        label.push_str("  · local");
                    }
                    let entry = flat_owned(
                        label,
                        act(Act::Select(variable.id)),
                        selected == Some(variable.id),
                    );
                    rows = rows.push(indented(entry));
                }
                rows = rows.push(indented(flat(
                    "+  New variable",
                    Some(act(Act::Create(NewSymbol::Member))),
                    false,
                )));
                if let Some(function) = owner(self) {
                    rows = rows.push(indented(flat(
                        "+  New local variable",
                        Some(act(Act::Create(NewSymbol::Local(function)))),
                        false,
                    )));
                }
            }
            Group::Signals | Group::Types | Group::Modules => {
                rows = rows.push(indented(
                    container(muted("Not available in this version")).padding([5, 8]),
                ));
            }
            Group::Graphs => {}
        }
        rows.into()
    }

    /// Palette entries for what the document declares, as usable from the
    /// graph in front.
    pub(super) fn declared_catalog(&self, add: bool) -> Element<'_, Message> {
        let mut items = column![].spacing(4);
        let Some(authoring) = self.authoring() else {
            return items.into();
        };
        let entry = |label: String, kind: Kind| {
            if !contains_ascii(&label, &self.search)
                && !contains_ascii(kind.category(), &self.search)
            {
                return None;
            }
            Some(catalog_item(
                label,
                kind.category(),
                add.then_some(Message::Add(kind)),
            ))
        };
        for variable in self.visible_variables() {
            let get = entry(labelled("Get ", &variable.name), Kind::Get(variable.id));
            let set = entry(labelled("Set ", &variable.name), Kind::Set(variable.id));
            items = items.extend(get.into_iter().chain(set));
        }
        let body = owner(self);
        for function in &authoring.symbols().functions {
            let Some(name) = authoring.name(function.graph) else {
                continue;
            };
            let call = entry(labelled("Call ", name), Kind::Call(function.id));
            let back = if body == Some(function.id) {
                entry(labelled("Return from ", name), Kind::Return(function.id))
            } else {
                None
            };
            items = items.extend(call.into_iter().chain(back));
        }
        items.into()
    }

    /// The Inspector form of the selected declaration, if one is selected.
    pub(super) fn declaration_form(&self) -> Option<Element<'_, Message>> {
        let id = self.declarations.selected()?;
        let authoring = self.authoring()?;
        let symbols = authoring.symbols();
        if let Some(variable) = symbols.variable(id) {
            return Some(self.variable_form(authoring, variable));
        }
        Some(self.function_form(symbols.function(id)?))
    }

    fn name_field(&self) -> Element<'_, Message> {
        field(
            "Name",
            text_input("Name", &self.declarations.name)
                .id(crate::studio::keys::NAME_ID)
                .on_input(|value| act(Act::Name(value)))
                .on_submit(act(Act::CommitName))
                .padding([6, 8])
                .size(12)
                .width(190),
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
            action("Duplicate", Some(act(Act::Duplicate(id)))),
            action("Delete", Some(act(Act::Delete(id)))),
        ]
        .spacing(6)
        .wrap()
        .into()
    }

    fn variable_form<'a>(
        &'a self,
        authoring: &'a Authoring,
        variable: &'a Variable,
    ) -> Element<'a, Message> {
        let scope = match variable.scope {
            Scope::Member => "Member of the document",
            Scope::Local(function) => {
                let owner = authoring.symbols().function(function);
                owner
                    .and_then(|owner| authoring.name(owner.graph))
                    .map_or("Local", |name| name)
            }
        };
        let default: Element<'a, Message> = match &variable.default {
            visual::graph::Literal::Boolean(value) => checkbox(*value)
                .on_toggle(|flag| act(Act::Flag(flag)))
                .size(14)
                .into(),
            _ => text_input("Default value", &self.declarations.value)
                .on_input(|value| act(Act::Value(value)))
                .on_submit(act(Act::CommitValue))
                .padding([6, 8])
                .size(12)
                .width(190)
                .into(),
        };
        column![
            section("⌄  Variable"),
            self.name_field(),
            property(
                if variable.scope == Scope::Member {
                    "Scope"
                } else {
                    "Local to"
                },
                scope
            ),
            field(
                "Type",
                pick_list(DataType::ALL, Some(variable.ty()), |ty| act(Act::Retype(
                    ty
                )))
                .text_size(12)
                .width(190)
            ),
            field("Default", default),
            field(
                "Access",
                pick_list(Access::ALL, Some(variable.access), |access| act(
                    Act::Access(access)
                ))
                .text_size(12)
                .width(190)
            ),
            muted("Press Enter to apply a name or a default value."),
            self.declaration_error(),
            section("⌄  Use in the open graph"),
            row![
                action("Add Get", Some(act(Act::Place(Kind::Get(variable.id))))),
                action("Add Set", Some(act(Act::Place(Kind::Set(variable.id))))),
            ]
            .spacing(6),
            self.common_actions(variable.id),
        ]
        .spacing(10)
        .into()
    }

    /// What the Inspector adds for a node that holds a constant or refers to
    /// a declaration.
    pub(super) fn node_declaration<'a>(&'a self, node: &'a Node) -> Element<'a, Message> {
        if let Some(literal) = node.literal() {
            let value: Element<'a, Message> = match literal {
                visual::graph::Literal::Boolean(value) => checkbox(*value)
                    .on_toggle(|flag| act(Act::NodeFlag(flag)))
                    .size(14)
                    .into(),
                _ => text_input("Value", &self.declarations.node_value)
                    .on_input(|value| act(Act::NodeValue(value)))
                    .on_submit(act(Act::CommitNodeValue))
                    .padding([6, 8])
                    .size(12)
                    .width(168)
                    .into(),
            };
            return column![field("Value", value), self.declaration_error()]
                .spacing(6)
                .into();
        }
        match node.kind().symbol() {
            Some(id) => row![
                action("Go to definition", Some(act(Act::Definition))),
                action("Find references", Some(act(Act::References(id)))),
            ]
            .spacing(6)
            .width(Fill)
            .wrap()
            .into(),
            None => space::vertical().height(0).into(),
        }
    }
}

fn flat_owned(label: String, message: Message, selected: bool) -> Element<'static, Message> {
    iced::widget::button(text(label).size(12))
        .padding([6, 8])
        .width(Fill)
        .style(if selected {
            theme::selected
        } else {
            theme::flat
        })
        .on_press(message)
        .into()
}
