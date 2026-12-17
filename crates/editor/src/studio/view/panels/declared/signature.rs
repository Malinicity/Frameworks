//! The signature editor of a function: its parameters, results and actions.

use super::{act, muted, owner, section};
use crate::studio::declare::{Act, NewSymbol, PortEdit, PortRow};
use crate::studio::view::{action, flat};
use crate::studio::{Message, Studio};
use iced::widget::{column, pick_list, row, text_input};
use iced::{Element, Fill};
use visual::graph::{DataType, Kind};
use visual::semantic::Function;

impl Studio {
    fn port_rows<'a>(&'a self, output: bool, rows: &'a [PortRow]) -> Element<'a, Message> {
        let edit = move |edit: PortEdit| act(Act::Port(output, edit));
        let mut list = column![].spacing(8);
        for (index, port) in rows.iter().enumerate() {
            let value = text_input("Default", &port.value)
                .on_input(move |value| edit(PortEdit::Value(index, value)))
                .padding([5, 7])
                .size(12)
                .width(Fill);
            list = list.push(
                column![
                    row![
                        text_input("Name", &port.name)
                            .on_input(move |name| edit(PortEdit::Name(index, name)))
                            .padding([5, 7])
                            .size(12)
                            .width(Fill),
                        flat(
                            "↑",
                            (index > 0).then(|| edit(PortEdit::Raise(index))),
                            false
                        ),
                        flat("✕", Some(edit(PortEdit::Remove(index))), false),
                    ]
                    .spacing(4)
                    .align_y(iced::alignment::Vertical::Center),
                    row![
                        pick_list(DataType::ALL, Some(port.ty), move |ty| edit(
                            PortEdit::Type(index, ty)
                        ))
                        .text_size(12)
                        .width(104),
                        value,
                    ]
                    .spacing(4)
                    .align_y(iced::alignment::Vertical::Center),
                ]
                .spacing(4),
            );
        }
        if rows.is_empty() {
            list = list.push(muted(if output {
                "No results"
            } else {
                "No parameters"
            }));
        }
        list.push(action(
            if output {
                "+  Add result"
            } else {
                "+  Add parameter"
            },
            Some(edit(PortEdit::Add)),
        ))
        .into()
    }

    pub(super) fn function_form<'a>(&'a self, function: &'a Function) -> Element<'a, Message> {
        let id = function.id;
        let inside = owner(self) == Some(id);
        let mut form = column![
            section("⌄  Function"),
            self.name_field(),
            muted("Press Enter to apply the name. Calls follow it."),
            row![
                action("Open body", Some(act(Act::OpenBody(id)))),
                action("Add call", Some(act(Act::Place(Kind::Call(id))))),
                action(
                    "Add return",
                    inside.then(|| act(Act::Place(Kind::Return(id))))
                ),
            ]
            .spacing(6)
            .wrap(),
            action(
                "+  New local variable",
                Some(act(Act::Create(NewSymbol::Local(id))))
            ),
        ]
        .spacing(10);
        if let Some(signature) = self.declarations.signature() {
            form = form
                .push(section("⌄  Parameters"))
                .push(self.port_rows(false, &signature.inputs))
                .push(section("⌄  Results"))
                .push(self.port_rows(true, &signature.outputs))
                .push(
                    row![
                        action("Apply signature", Some(act(Act::ApplySignature))),
                        action("Reset", Some(act(Act::ResetSignature))),
                    ]
                    .spacing(6),
                );
        }
        form.push(self.declaration_error())
            .push(self.common_actions(id))
            .into()
    }
}
