//! Diagnostics of the document in front and references of the inspected
//! declaration, as dock listings that lead to the node they describe.

use crate::studio::declare::{Act, full_name};
use crate::studio::view::flat;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::widget::{column, container, row, scrollable, text};
use iced::{Element, Fill};
use visual::authoring::{Authoring, Code, Diagnostic, Severity};
use visual::document::GraphId;

fn graph_name(authoring: &Authoring, graph: Option<GraphId>) -> &str {
    match graph.and_then(|graph| authoring.name(graph)) {
        Some(name) => name,
        None => "Document",
    }
}

/// What a finding is about: a declaration, or the graph of a node.
fn subject(authoring: &Authoring, finding: &Diagnostic) -> String {
    let declared = finding.symbol.filter(|_| finding.node.is_none());
    let named = declared.and_then(|id| full_name(authoring, id));
    match named {
        Some(name) => name,
        None => String::from(graph_name(authoring, Some(finding.graph))),
    }
}

impl Studio {
    pub(super) fn diagnostics_list(&self) -> Element<'_, Message> {
        let mut entries = column![].spacing(5);
        let findings = self.declarations.findings();
        let Some(document) = self.workspace.document() else {
            return entries.into();
        };
        let authoring = document.authoring();
        if findings.is_empty() {
            entries = entries.push(
                text("No findings in the variables and functions of this document.")
                    .size(12)
                    .color(theme::colors().muted),
            );
        }
        for finding in findings {
            let severity = finding.code.severity();
            let color = match severity {
                Severity::Error => theme::colors().red,
                Severity::Warning => theme::colors().accent,
            };
            let target = Message::Declare(self.finding_target(finding));
            // What the author of a deprecated member says to use instead.
            let said = finding
                .symbol
                .filter(|_| finding.code == Code::DeprecatedUse);
            let note = said.and_then(|id| {
                authoring.deprecation_of(id, |document| {
                    let mut open = self.workspace.documents().iter();
                    Some(open.find(|other| other.id() == document)?.authoring())
                })
            });
            let message = match note.filter(|note| !note.is_empty()) {
                Some(note) => ["Deprecated · ", note].concat(),
                None => String::from(finding.code.message()),
            };
            entries = entries.push(
                row![
                    text(finding.code.id()).size(11).color(color).width(52),
                    text(severity.label()).size(11).color(color).width(54),
                    container(flat(message, Some(target), false).width(Fill).clip(true))
                        .width(Fill),
                    text(subject(authoring, finding))
                        .size(11)
                        .color(theme::colors().muted),
                ]
                .spacing(8)
                .align_y(iced::alignment::Vertical::Center),
            );
        }
        scrollable(container(entries).padding([4, 10]))
            .height(Fill)
            .width(Fill)
            .into()
    }

    /// References of the inspected declaration. `None` while none is inspected.
    pub(super) fn reference_list(&self) -> Option<Element<'_, Message>> {
        self.declarations.selected()?;
        let authoring = self.workspace.document()?.authoring();
        let mut entries = column![text("References in this document").size(13)].spacing(5);
        for reference in self.declarations.references() {
            let target = reference
                .graph
                .map(|graph| Message::Declare(Act::Goto(graph, reference.node)));
            let node = reference.node.and_then(|id| {
                let session = authoring.session(reference.graph?)?;
                Some(session.graph().node(id)?.title())
            });
            let label = node.map_or("Declared here", |title| title);
            entries = entries.push(
                row![
                    text(reference.role.label())
                        .size(11)
                        .color(theme::colors().muted)
                        .width(84),
                    container(flat(label, target, false).width(Fill).clip(true)).width(Fill),
                    text(graph_name(authoring, reference.graph))
                        .size(11)
                        .color(theme::colors().muted),
                ]
                .spacing(8)
                .align_y(iced::alignment::Vertical::Center),
            );
        }
        Some(
            scrollable(container(entries).padding([6, 10]))
                .height(Fill)
                .width(Fill)
                .into(),
        )
    }
}
