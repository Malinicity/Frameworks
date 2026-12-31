//! The Inspector of a member that Godot shows in its own.

use super::forms::{Choice, chooser};
use super::{act, field, labelled, muted, section, wide};
use crate::dropdown::pick_list;
use crate::studio::declare::{Act, Change, Part, text_of};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use iced::widget::{checkbox, column, text_input};
use iced::{Element, Fill};
use visual::authoring::Authoring;
use visual::semantic::{Accessors, Exported, Hint, Scope, Variable};

/// A hint in a list, named by what it is and not by its details.
#[derive(Clone)]
struct Way(Hint);

impl PartialEq for Way {
    fn eq(&self, other: &Self) -> bool {
        self.0.label() == other.0.label()
    }
}

impl std::fmt::Display for Way {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0.label())
    }
}

fn change(change: Change) -> Message {
    act(Act::Export(change))
}

fn check(name: &'static str, held: bool, to: fn(bool) -> Change) -> Element<'static, Message> {
    let toggle = move |on| change(to(on));
    field(
        name,
        crate::access::check(
            name,
            held,
            Some(toggle(!held)),
            checkbox(held).size(14).on_toggle(toggle),
        ),
    )
}

/// The functions of the class that can read or write the member.
fn accessors(authoring: &Authoring, variable: &Variable, writes: bool) -> Vec<Choice> {
    let mut choices = Vec::from([Choice {
        id: None,
        label: String::from("The value itself"),
    }]);
    let Scope::Class(class) = variable.scope else {
        return choices;
    };
    let symbols = authoring.symbols();
    let serves = |id| {
        let mut held = Accessors::default();
        let side = if writes { &mut held.set } else { &mut held.get };
        *side = Some(id);
        symbols.serves(class, held, variable.ty())
    };
    let own = symbols.functions.iter().filter(|held| serves(held.id));
    choices.extend(own.filter_map(|held| {
        Some(Choice {
            id: Some(held.id),
            label: String::from(authoring.name(held.graph)?),
        })
    }));
    choices
}

impl Studio {
    fn export_text<'a>(
        &'a self,
        name: &'a str,
        export: &Exported,
        part: Part,
    ) -> Element<'a, Message> {
        let typed = self.declarations.export.as_ref();
        let typed = typed.filter(|(held, _)| *held == part);
        let text = match typed {
            Some((_, text)) => text.clone(),
            None => text_of(export, part),
        };
        field(
            name,
            crate::access::field(
                name,
                text_input("", &text)
                    .on_input(move |text| change(Change::Typed(part, text)))
                    .on_submit(change(Change::Commit(part)))
                    .padding([6, 8])
                    .size(12)
                    .width(Fill),
            ),
        )
    }

    /// How Godot shows `variable`, for a member of a class.
    pub(super) fn export_form<'a>(
        &'a self,
        authoring: &'a Authoring,
        variable: &'a Variable,
    ) -> Element<'a, Message> {
        let Scope::Class(_) = variable.scope else {
            return column![].into();
        };
        let mut form = column![section("Godot Inspector")].spacing(10);
        let Some(export) = variable.export.as_deref() else {
            if !authoring.symbols().is_exportable(variable.ty()) {
                return form
                    .push(muted("Godot cannot show a member of this type."))
                    .into();
            }
            return form
                .push(check("Show in Godot", false, Change::Shown))
                .into();
        };
        form = form.push(check("Show in Godot", true, Change::Shown));
        form = form.push(self.export_text("Property", export, Part::Name));
        let ways: Vec<Way> = Hint::offered(variable.ty()).into_iter().map(Way).collect();
        let current = Some(Way(export.hint.clone()));
        let pick = |way: Way| change(Change::Hint(way.0));
        form = form.push(field(
            "Edited as",
            crate::access::choice(
                "Edited as",
                ways.clone(),
                current.clone(),
                pick,
                pick_list(ways, current, pick).text_size(12).width(Fill),
            ),
        ));
        match &export.hint {
            Hint::Range(range) => {
                for (name, part) in [
                    ("Minimum", Part::Min),
                    ("Maximum", Part::Max),
                    ("Step", Part::Step),
                    ("Unit", Part::Suffix),
                ] {
                    form = form.push(self.export_text(name, export, part));
                }
                form = form.push(check("Allow less", range.below, Change::Below));
                form = form.push(check("Allow more", range.above, Change::Above));
            }
            Hint::File(_) => {
                form = form.push(self.export_text("Files", export, Part::Detail));
            }
            Hint::Flags(_) => {
                form = form.push(self.export_text("Flag names", export, Part::Detail));
            }
            _ => {}
        }
        form = form.push(self.export_text("Group", export, Part::Group));
        if export.group.is_some() {
            form = form.push(self.export_text("Subgroup", export, Part::Subgroup));
        }
        form = form.push(self.export_text("Help", export, Part::Help));
        let (reads, writes) = (
            accessors(authoring, variable, false),
            accessors(authoring, variable, true),
        );
        form = form.push(chooser("Read by", reads, export.accessors.get, |id| {
            Act::Export(Change::Getter(id))
        }));
        form = form.push(chooser("Written by", writes, export.accessors.set, |id| {
            Act::Export(Change::Setter(id))
        }));
        let default = authoring.symbols().value_text(&variable.default);
        let mut note = labelled("Instances that keep the default ", &default);
        note.push_str(" follow it when it changes, also one where it was chosen: scenes store only other values.");
        form = form.push(iced::widget::text(note).size(11));
        let owner = match variable.scope {
            Scope::Class(class) => authoring.symbols().class(class),
            _ => None,
        };
        form.push(owner.map(|class| {
            let ask = super::classes::scenes_of(&class.name);
            wide(action("Scenes that use the class…", Some(ask)))
        }))
        .into()
    }
}
