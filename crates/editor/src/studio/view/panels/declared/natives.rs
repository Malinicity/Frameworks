//! The Inspector for a class of the engine or of an extension, and for what the
//! document uses of one.

use super::signature::Rows;
use super::{act, flat_owned, labelled, muted, section};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::{column, row, text};
use visual::graph::{Kind, SymbolId};
use visual::semantic::{Holding, Native, NativeMember, NativeSort, Route, Shape, Symbols};

const COUNTED: &str = "A reference keeps it alive, and it ends with the last one. Two that hold each other never end: let one of them hold a WeakRef.";
const IDENTITY: &str = "A reference does not keep it alive. Using one whose object was freed is a fault of the node; Is valid asks before.";
const DYNAMIC: &str = "Called by its name. Nothing checks it before the game runs: there, a missing function or a value of another type is a fault of the node.";

/// What the Inspector calls a class taken from outside the documents.
const fn heading(sort: &NativeSort) -> &'static str {
    match sort {
        NativeSort::Script { path, .. } if path.is_empty() => "⌄  Class of an extension",
        NativeSort::Script { .. } => "⌄  Script (no longer supported)",
        _ => "⌄  Class of the engine",
    }
}

#[cfg(test)]
mod tests {
    use super::{NativeSort, heading};

    #[test]
    fn a_class_of_an_extension_is_not_called_a_script() {
        let class = |path: &str| NativeSort::Script {
            uid: "".into(),
            path: path.into(),
            engine: "Node".into(),
        };
        assert_eq!(heading(&class("")), "⌄  Class of an extension");
        assert_eq!(heading(&class("res://a.gd")), "⌄  Script (no longer supported)");
        assert_eq!(heading(&NativeSort::Class), "⌄  Class of the engine");
    }
}

impl Studio {
    pub(super) fn native_form<'a>(
        &'a self,
        symbols: &'a Symbols,
        id: SymbolId,
    ) -> Option<Element<'a, Message>> {
        if let Some((native, member)) = symbols.native_member(id) {
            return Some(self.native_member_form(symbols, (native, member)));
        }
        let native = symbols.native(id)?;
        let mut form = column![
            section(heading(&native.sort)),
            text(&*native.name).size(13),
        ];
        if let NativeSort::Script { path, engine, .. } = &native.sort {
            form = form
                .push(text(labelled("File: ", path)).size(12))
                .push(text(labelled("Extends: ", engine)).size(12));
        }
        if matches!(native.sort, NativeSort::Class | NativeSort::Script { .. }) {
            form = form.push(muted(match native.holding {
                Holding::Counted => COUNTED,
                Holding::Identity => IDENTITY,
            }));
        }
        form = form.push(muted("What this document uses of it:"));
        for member in &native.members {
            let label = String::from(&*member.name);
            form = form.push(flat_owned(label, act(Act::Select(member.id)), false, None));
        }
        let callable = matches!(native.sort, NativeSort::Class | NativeSort::Script { .. });
        if callable && !native.is_scripting() {
            form = form
                .push(action(
                    "+  Function by name",
                    Some(act(Act::Create(NewSymbol::Stated(id)))),
                ))
                .push(muted(
                    "For one that only some objects have, or that takes any number of values.",
                ));
        }
        let references = action("Find references", Some(act(Act::References(id))));
        Some(
            form.push(self.declaration_error())
                .push(references)
                .spacing(10)
                .into(),
        )
    }

    fn native_member_form<'a>(
        &'a self,
        symbols: &'a Symbols,
        (native, member): (&'a Native, &'a NativeMember),
    ) -> Element<'a, Message> {
        let id = member.id;
        let stated = member.route == Route::Stated;
        let mut form = column![section("⌄  Member of an object")];
        form = if stated {
            form.push(self.name_field())
        } else {
            form.push(text(&*member.name).size(13))
        };
        form = form.push(flat_owned(
            labelled("Of ", &native.name),
            act(Act::Select(native.id)),
            false,
            None,
        ));
        if symbols.is_dynamic(id) {
            form = form.push(muted(DYNAMIC));
        }
        if matches!(member.shape, Shape::Function { .. }) {
            form = form.push(row![action(
                "Add call",
                Some(act(Act::Place(Kind::Call(id))))
            )]);
        }
        if stated {
            form = form.push(self.port_form(symbols, Rows::PARAMETERS, Some(Rows::RESULTS)));
            return self.finish(form, id);
        }
        if self.declarations.form().is_some() {
            form = form
                .push(muted("The types it leaves open are for you to say."))
                .push(self.port_form(symbols, Rows::STATED, Some(Rows::GIVEN)));
        }
        let references = action("Find references", Some(act(Act::References(id))));
        form.push(self.declaration_error())
            .push(references)
            .spacing(10)
            .into()
    }
}
