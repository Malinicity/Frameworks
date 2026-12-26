//! The Inspector for a class that another document declares.

use super::{act, labelled, muted, section, wide};
use crate::studio::declare::{Act, declared_name};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::uniform::uniform;
use iced::Element;
use iced::widget::{column, text};
use visual::authoring::{Authoring, ImportedClass, Member, MemberKind};
use visual::graph::{Kind, SymbolId};

fn described(member: &Member<'_>) -> String {
    let mut label = match member.kind {
        MemberKind::Variable(ty) => {
            let mut label = labelled(member.name, " : ");
            label.push_str(&member.document.symbols().type_name(ty));
            label
        }
        MemberKind::Constant => labelled(member.name, "  · constant"),
        MemberKind::Function => labelled(member.name, "  · function"),
        MemberKind::Signal => labelled(member.name, "  · signal"),
    };
    label.push_str("  · ");
    label.push_str(member.visibility.label());
    label
}

impl Studio {
    /// A type or a macro that the engine or another document declares: what
    /// it holds is shown, and changed only where it is declared.
    pub(super) fn foreign_form<'a>(
        &'a self,
        authoring: &'a Authoring,
        id: SymbolId,
        uses: &[(&'static str, Kind)],
    ) -> Element<'a, Message> {
        let symbols = authoring.symbols();
        let mut form = column![section("Declared elsewhere")];
        if let Some(name) = declared_name(authoring, id) {
            form = form.push(text(name).size(13));
        }
        let add = uses
            .iter()
            .map(|&(label, kind)| action(label, Some(act(Act::Place(kind)))));
        form = form.push(uniform(add).fill());
        let typed = |name: &str, ty| {
            let mut line = labelled(name, " : ");
            line.push_str(&symbols.type_name(ty));
            line
        };
        if let Some(item) = symbols.structure(id) {
            for field in &item.fields {
                form = form.push(text(typed(&field.name, field.ty())).size(12));
            }
        }
        if let Some(item) = symbols.enumeration(id) {
            for case in &item.cases {
                form = form.push(text(&*case.name).size(12));
            }
        }
        if let Some(item) = symbols.expansion(id) {
            for tunnel in item.inputs.iter().chain(&item.outputs) {
                form = form.push(text(&*tunnel.name).size(12));
            }
        }
        if symbols.origin(id).is_some() {
            form = form
                .push(muted("Another document declares this. Change it there."))
                .push(wide(action("Take it again", Some(act(Act::TakeAgain(id))))));
        }
        self.finish(form, id)
    }

    pub(super) fn import_form<'a>(
        &'a self,
        authoring: &'a Authoring,
        id: SymbolId,
    ) -> Option<Element<'a, Message>> {
        let open = |document| {
            let mut open = self.workspace.documents().iter();
            Some(open.find(|other| other.id() == document)?.authoring())
        };
        let resolved = authoring.imported_class(id, open)?;
        let import = authoring.symbols().import(id)?;
        let mut form = column![
            section(if matches!(resolved, ImportedClass::Widget { .. }) {
                "Imported widget"
            } else if import.symbol.is_some() {
                "Imported class"
            } else {
                "Imported functions"
            }),
            self.name_field()
        ];
        match resolved {
            ImportedClass::Widget { .. } => {
                form = form.push(muted(
                    "A widget of another document. The controls of a widget here are instances of it.",
                ));
            }
            ImportedClass::Unavailable => {
                form = form.push(muted(
                    "The document this class comes from is not open. Open it to see its members.",
                ));
            }
            ImportedClass::Missing => {
                form = form.push(muted(
                    "The document this class comes from no longer declares it.",
                ));
            }
            ImportedClass::Resolved {
                members, complete, ..
            } => {
                form = form.push(muted(if members.is_empty() {
                    "This class has no members that another document can use."
                } else {
                    "Members another document can use:"
                }));
                for member in &members {
                    form = form.push(text(described(member)).size(12));
                }
                if !complete {
                    form = form.push(muted(
                        "It inherits from a document that is not open, so more members may exist.",
                    ));
                }
                let offered = authoring.interface_of(id, open);
                if offered.is_some_and(|offered| !offered.matches(import)) {
                    let label = if import.members.is_empty() {
                        "Use these members"
                    } else {
                        "Update members"
                    };
                    form = form.push(wide(action(label, Some(act(Act::TakeMembers(id))))));
                }
            }
        }
        for name in &import.withheld {
            let mut note = String::from(&**name);
            note.push_str(" needs a type this document does not have.");
            form = form.push(text(note).size(12));
        }
        if !import.withheld.is_empty() {
            form = form.push(wide(action(
                "Take their types too",
                Some(act(Act::TakeTypes(id))),
            )));
        }
        Some(self.finish(form, id))
    }
}
