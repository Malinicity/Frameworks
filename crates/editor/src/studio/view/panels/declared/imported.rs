//! The Inspector for a class that another document declares.

use super::{act, labelled, muted, section};
use crate::studio::declare::Act;
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::{column, text};
use visual::authoring::{Authoring, ImportedClass, Member, MemberKind};
use visual::graph::SymbolId;

fn described(member: &Member<'_>) -> String {
    let mut label = match member.kind {
        MemberKind::Variable(ty) => {
            let mut label = labelled(member.name, " : ");
            label.push_str(&member.document.symbols().type_name(ty));
            label
        }
        MemberKind::Function => labelled(member.name, "  · function"),
        MemberKind::Signal => labelled(member.name, "  · signal"),
    };
    label.push_str("  · ");
    label.push_str(member.visibility.label());
    label
}

impl Studio {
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
        let mut form = column![section("⌄  Imported class"), self.name_field()];
        match resolved {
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
                    form = form.push(action(label, Some(act(Act::TakeMembers(id)))));
                }
            }
        }
        for name in &import.withheld {
            let mut note = String::from(&**name);
            note.push_str(" cannot be used here: it has a type only its own document declares.");
            form = form.push(text(note).size(12));
        }
        Some(self.finish(form, id))
    }
}
