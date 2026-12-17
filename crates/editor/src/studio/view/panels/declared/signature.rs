//! The rows of a declaration's ports: parameters, results, fields, cases or
//! tunnels, edited in place and applied together.

use super::{act, muted, section, types};
use crate::studio::declare::{Act, PortEdit, PortRow};
use crate::studio::view::{action, flat};
use crate::studio::{Message, Studio};
use iced::widget::{checkbox, column, pick_list, row, text_input};
use iced::{Element, Fill};
use visual::semantic::Symbols;

/// How one list of rows is presented.
#[derive(Clone, Copy)]
pub(super) struct Rows {
    pub title: &'static str,
    pub empty: &'static str,
    pub add: &'static str,
    pub output: bool,
    /// Rows have a type and a default value.
    pub typed: bool,
    /// Rows may carry execution instead of a value.
    pub execution: bool,
}

impl Rows {
    const fn ports(title: &'static str, empty: &'static str, add: &'static str) -> Self {
        Self {
            title,
            empty,
            add,
            output: false,
            typed: true,
            execution: false,
        }
    }

    pub const PARAMETERS: Self = Self::ports("⌄  Parameters", "No parameters", "+  Add parameter");
    pub const RESULTS: Self = Self {
        output: true,
        ..Self::ports("⌄  Results", "No results", "+  Add result")
    };
    pub const FIELDS: Self = Self::ports("⌄  Fields", "No fields", "+  Add field");
    pub const CASES: Self = Self {
        typed: false,
        ..Self::ports("⌄  Cases", "No cases", "+  Add case")
    };
    pub const INPUTS: Self = Self {
        execution: true,
        ..Self::ports("⌄  Input tunnels", "No input tunnels", "+  Add input")
    };
    pub const OUTPUTS: Self = Self {
        output: true,
        execution: true,
        ..Self::ports("⌄  Output tunnels", "No output tunnels", "+  Add output")
    };
}

impl Studio {
    fn port_rows<'a>(
        &'a self,
        symbols: &'a Symbols,
        shape: Rows,
        rows: &'a [PortRow],
    ) -> Element<'a, Message> {
        let output = shape.output;
        let edit = move |edit: PortEdit| act(Act::Port(output, edit));
        let mut list = column![].spacing(8);
        for (index, port) in rows.iter().enumerate() {
            let mut item = column![
                row![
                    crate::access::field(
                        "Port name",
                        text_input("Name", &port.name)
                            .on_input(move |name| edit(PortEdit::Name(index, name)))
                            .padding([5, 7])
                            .size(12)
                            .width(Fill)
                    ),
                    flat(
                        "↑",
                        (index > 0).then(|| edit(PortEdit::Raise(index))),
                        false
                    )
                    .name("Move port up"),
                    flat("✕", Some(edit(PortEdit::Remove(index))), false).name("Remove port"),
                ]
                .spacing(4)
                .align_y(iced::alignment::Vertical::Center)
            ]
            .spacing(4);
            if shape.execution {
                item = item.push(crate::access::check(
                    "",
                    port.execution,
                    Some(edit(PortEdit::Execution(index, !port.execution))),
                    checkbox(port.execution)
                        .label("Carries execution")
                        .on_toggle(move |flag| edit(PortEdit::Execution(index, flag)))
                        .size(14)
                        .text_size(12),
                ));
            }
            if shape.typed && !port.execution {
                let options = types::options(symbols, port.ty);
                let current = types::option(symbols, port.ty);
                item = item.push(
                    column![
                        crate::access::choice(
                            "Port type",
                            options.clone(),
                            Some(current.clone()),
                            move |choice| edit(PortEdit::Type(index, choice.ty)),
                            pick_list(options, Some(current), move |choice| edit(PortEdit::Type(
                                index, choice.ty
                            )))
                            .text_size(12)
                            .width(Fill)
                        ),
                        crate::access::field(
                            "Port default value",
                            text_input(types::hint(port.ty), &port.value)
                                .on_input(move |value| edit(PortEdit::Value(index, value)))
                                .padding([5, 7])
                                .size(12)
                                .width(Fill)
                        ),
                    ]
                    .spacing(4),
                );
            }
            list = list.push(item);
        }
        if rows.is_empty() {
            list = list.push(muted(shape.empty));
        }
        list.push(action(shape.add, Some(edit(PortEdit::Add))))
            .into()
    }

    /// The editable ports of the selected declaration, with the buttons that
    /// apply or discard them.
    pub(super) fn port_form<'a>(
        &'a self,
        symbols: &'a Symbols,
        inputs: Rows,
        outputs: Option<Rows>,
    ) -> Element<'a, Message> {
        let mut form = column![].spacing(10);
        let Some(rows) = self.declarations.form() else {
            return form.into();
        };
        form = form
            .push(section(inputs.title))
            .push(self.port_rows(symbols, inputs, &rows.inputs));
        if let Some(outputs) = outputs {
            form = form.push(section(outputs.title)).push(self.port_rows(
                symbols,
                outputs,
                &rows.outputs,
            ));
        }
        form.push(
            row![
                action("Apply", Some(act(Act::ApplySignature))),
                action("Reset", Some(act(Act::ResetSignature))),
            ]
            .spacing(6),
        )
        .into()
    }
}
