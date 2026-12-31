//! Diagnostics of the document in front and references of the inspected
//! declaration, as dock listings that lead to the node they describe.

use crate::named::finding_words;
use crate::studio::build::{Filter, Group, Msg, node_place};
use crate::studio::declare::{Act, full_name};
use crate::studio::view::chip;
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::{Uniform, uniform};
use iced::widget::{column, container, row, scrollable, text};
use iced::{Element, Fill, Length};
use visual::authoring::{Authoring, Code, Diagnostic, Severity};
use visual::document::GraphId;

fn graph_name(authoring: &Authoring, graph: Option<GraphId>) -> &str {
    match graph.and_then(|graph| authoring.name(graph)) {
        Some(name) => name,
        None => "Document",
    }
}

/// What a finding is about: its graph, node and pin, as far as it has them, or
/// else the declaration.
fn subject(authoring: &Authoring, finding: &Diagnostic) -> String {
    let mut place = String::new();
    if let Some(node) = finding.node {
        node_place(&mut place, authoring, (finding.graph, node), finding.pin);
    } else if let Some(name) = finding.symbol.and_then(|id| full_name(authoring, id)) {
        return name;
    }
    match place.strip_prefix(" · ") {
        Some(place) => String::from(place),
        None => String::from(graph_name(authoring, Some(finding.graph))),
    }
}

/// What the row of a finding says. `replaced_by` is what the author of a
/// deprecated member says to use instead.
fn said(authoring: &Authoring, finding: &Diagnostic, replaced_by: Option<&str>) -> String {
    let note = replaced_by.filter(|note| !note.is_empty());
    match note {
        Some(note) => ["Deprecated · ", note].concat(),
        None => finding_words(finding, authoring.symbols()),
    }
}

const fn group(severity: Severity) -> Group {
    match severity {
        Severity::Error => Group::Errors,
        Severity::Warning => Group::Warnings,
    }
}

/// The findings of the severities that are not turned off.
fn listed(findings: &[Diagnostic], filter: Filter) -> impl Iterator<Item = &Diagnostic> {
    let kept = move |held: &&Diagnostic| filter.shows(group(held.code.severity()));
    findings.iter().filter(kept)
}

/// A switch for each severity found. One that is off stays, so that it can be
/// turned on again.
fn switches(findings: &[Diagnostic], filter: Filter) -> Uniform<'static, Message> {
    let found = Group::ALL.into_iter().filter(|severity| {
        let mut found = findings.iter();
        !filter.shows(*severity) || found.any(|held| group(held.code.severity()) == *severity)
    });
    uniform(found.map(|severity| {
        let toggle = Some(Message::Build(Msg::ShowFinding(severity)));
        chip(severity.label(), toggle, filter.shows(severity))
    }))
}

/// A row of a result list: the whole row is pressed and its words start at the
/// same edge as those of the rows around it.
pub(super) fn result_row<'a>(
    words: impl text::IntoFragment<'a>,
    message: Option<Message>,
    active: bool,
) -> crate::access::Button<'a> {
    crate::access::button(text(words).size(13))
        .padding([5, 8])
        .width(Fill)
        .clip(true)
        .style(if active {
            theme::selected
        } else {
            theme::raised
        })
        .on_press_maybe(message)
}

impl Studio {
    pub(super) fn diagnostics_list(&self) -> Element<'_, Message> {
        let mut entries = column![].spacing(5);
        let findings = self.declarations.findings();
        let Some(document) = self.workspace.document() else {
            return entries.into();
        };
        let authoring = document.authoring();
        let filter = self.build.finding_filter;
        entries = entries.push(switches(findings, filter));
        if findings.is_empty() {
            entries = entries.push(
                text("No findings in the variables and functions of this document.")
                    .size(12)
                    .color(theme::colors().muted),
            );
        }
        for finding in listed(findings, filter) {
            let severity = finding.code.severity();
            let color = match severity {
                Severity::Error => theme::colors().red,
                Severity::Warning => theme::colors().warning,
            };
            let target = Message::Declare(self.finding_target(finding));
            // What the author of a deprecated member says to use instead.
            let deprecated = finding
                .symbol
                .filter(|_| finding.code == Code::DeprecatedUse);
            let note = deprecated.and_then(|id| {
                authoring.deprecation_of(id, |document| {
                    let mut open = self.workspace.documents().iter();
                    Some(open.find(|other| other.id() == document)?.authoring())
                })
            });
            let message = said(authoring, finding, note);
            entries = entries.push(
                row![
                    text(finding.code.id()).size(11).color(color).width(52),
                    text(severity.label()).size(11).color(color).width(54),
                    container(result_row(message, Some(target), false))
                        .width(Length::FillPortion(3)),
                    text(subject(authoring, finding))
                        .size(11)
                        .color(theme::colors().muted)
                        .width(Length::FillPortion(2)),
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
                    container(result_row(label, target, false)).width(Length::FillPortion(3)),
                    text(graph_name(authoring, reference.graph))
                        .size(11)
                        .color(theme::colors().muted)
                        .width(Length::FillPortion(1)),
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

#[cfg(test)]
mod tests {
    use super::{listed, said, subject};
    use crate::named::tests::unfinished;
    use crate::studio::build::{Group, Msg};
    use crate::studio::draft::{Draft, Outcome};
    use crate::studio::{Message, Studio};
    use visual::authoring::{Code, Diagnostic, PortDraft, Refactor};
    use visual::graph::{GraphError, Kind, Literal, Pin};

    #[test]
    fn a_table_that_lacks_a_value_names_its_row_and_field() -> Outcome {
        let mut draft = Draft::new(32)?;
        type Error = Box<dyn std::error::Error>;
        let table = unfinished(|refactor| Ok::<_, Error>(draft.commit(refactor)?.symbol))?;
        let found = draft.authoring.diagnostics().into_iter();
        let mut found = found.filter(|held| held.code == Code::MissingValue);
        let found = found.find(|held| held.symbol == Some(table));
        let found = found.ok_or("nothing is missed")?;
        let words = said(&draft.authoring, &found, None);
        assert!(words.ends_with(", row Hero, field which)"), "{words}");
        Ok(())
    }

    /// A function that answers nothing on the output it declares.
    fn unanswered() -> Result<(Draft, Diagnostic, Diagnostic), Box<dyn std::error::Error>> {
        let mut draft = Draft::new(31)?;
        let (id, graph, entry) = draft.function("half")?;
        let part = PortDraft {
            id: None,
            name: "part".into(),
            default: Literal::Integer(0),
        };
        draft.commit(&Refactor::SetSignature {
            id,
            inputs: Vec::new(),
            outputs: vec![part],
        })?;
        let missing = draft.authoring.diagnostics().into_iter();
        let mut missing = missing.filter(|held| held.code == Code::MissingReturn);
        let missing = missing.next().ok_or("a return is not missed")?;
        let ret = draft.place(graph, Kind::Return(id))?;
        draft.connect(graph, (entry, Pin::Next), (ret, Pin::Enter))?;
        let found = draft.authoring.diagnostics().into_iter();
        let mut found = found.filter(|held| held.code == Code::UnconnectedResult);
        let found = found.next().ok_or("the result is not missed")?;
        Ok((draft, found, missing))
    }

    #[test]
    fn a_finding_says_its_graph_and_the_node_and_pin_it_has() -> Outcome {
        let (draft, found, missing) = unanswered()?;
        let node = found.node.ok_or("no node")?;
        let session = draft.authoring.session(found.graph).ok_or("no graph")?;
        let title = session.graph().node(node).ok_or("no node")?.title();
        let number = node.number().to_string();
        let place = ["half · ", title, " (node ", &number, ") · input part"].concat();
        assert_eq!(subject(&draft.authoring, &found), place);
        let whole = Diagnostic { pin: None, ..found };
        let place = ["half · ", title, " (node ", &number, ")"].concat();
        assert_eq!(subject(&draft.authoring, &whole), place);
        // One about a declaration has no node to name.
        assert_eq!(subject(&draft.authoring, &missing), "half");
        Ok(())
    }

    #[test]
    fn a_severity_turned_off_in_diagnostics_is_left_out_of_that_tab_alone() -> Outcome {
        let (_, error, _) = unanswered()?;
        let warning = Diagnostic {
            code: Code::DeprecatedUse,
            ..error
        };
        let findings = [error, warning];
        let mut studio = Studio::new().map_err(GraphError::message)?;
        let shown = |studio: &Studio| {
            let shown = listed(&findings, studio.build.finding_filter);
            shown.map(|held| held.code).collect::<Vec<_>>()
        };
        let toggle = |studio: &mut Studio, group| {
            drop(studio.update(Message::Build(Msg::ShowFinding(group))));
        };
        assert_eq!(shown(&studio), [error.code, warning.code]);
        toggle(&mut studio, Group::Warnings);
        assert_eq!(shown(&studio), [error.code]);
        assert!(studio.build.filter.shows(Group::Warnings), "Output's own");
        toggle(&mut studio, Group::Errors);
        assert_eq!(shown(&studio), []);
        toggle(&mut studio, Group::Warnings);
        toggle(&mut studio, Group::Errors);
        assert_eq!(shown(&studio), [error.code, warning.code]);
        Ok(())
    }
}
