//! The authoring environment, as the preferences show it: one row per part of
//! the machine, what it lacks and what can be done about it.

use super::{primary, secondary};
use crate::studio::Message;
use crate::studio::authoring::{Msg, Page, Phase, State, label, message};
use crate::theme;
use crate::uniform::uniform;
use builder::{CheckReport, Component, FindingKind};
use iced::widget::{Column, column, container, row, scrollable, space, text};
use iced::{Element, Fill};

const HEIGHT: u32 = 240;
/// The last lines of a setup that are shown while it runs.
const SHOWN: usize = 6;
/// The column of what can be done about a part.
const ACTIONS: u32 = 180;

const PARTS: [Component; 8] = [
    Component::Godot,
    Component::Rustup,
    Component::Rust,
    Component::Cargo,
    Component::Msvc,
    Component::Sdk,
    Component::Dependencies,
    Component::Disk,
];

fn ask(msg: Msg) -> Message {
    Message::Authoring(msg)
}

fn muted(content: &str) -> Element<'_, Message> {
    text(content).size(12).color(theme::colors().muted).into()
}

/// What the row of a part says about it.
fn state(report: &CheckReport, part: Component, verified: bool) -> Option<&'static str> {
    let finding = report
        .findings
        .iter()
        .chain(&report.warnings)
        .find(|held| held.component == part);
    let present = report.versions.iter().any(|(held, _)| *held == part)
        || (matches!(part, Component::Dependencies | Component::Disk) && report.identity.is_some());
    Some(match finding.map(|held| held.kind) {
        Some(FindingKind::Missing) if part == Component::Dependencies => "Needs download",
        Some(FindingKind::Missing) => "Missing",
        Some(FindingKind::Incompatible) => "Wrong version",
        Some(FindingKind::Unusable) if matches!(part, Component::Msvc | Component::Sdk) => {
            "Cannot link"
        }
        Some(FindingKind::Unusable) => "Unusable",
        Some(FindingKind::InsufficientSpace) => "Low space",
        Some(FindingKind::Unverified) => "Unverified",
        None if part == Component::Rustup => return None,
        None if present && verified => "Ready",
        None if present => "Detected",
        None => "Not checked",
    })
}

/// What the user can do about what a part lacks. A missing toolchain is set up
/// by the button under the rows.
fn actions(report: &CheckReport, part: Component) -> &'static [(&'static str, Msg)] {
    let Some(finding) = report.findings.iter().find(|held| held.component == part) else {
        return &[];
    };
    match (part, finding.kind) {
        (Component::Rustup, _) => &[("Get rustup", Msg::Visit(Page::Rustup))],
        (Component::Rust | Component::Cargo, FindingKind::Incompatible) => {
            &[("Install required version", Msg::SetUp)]
        }
        (Component::Msvc, FindingKind::Missing) => {
            &[("Install build tools", Msg::Visit(Page::BuildTools))]
        }
        (Component::Sdk, _) => &[("Open setup", Msg::Visit(Page::BuildTools))],
        (Component::Godot, _) => &[
            ("Select engine", Msg::SelectEngine),
            ("Download Godot", Msg::Visit(Page::Godot)),
        ],
        (Component::Dependencies, _) => &[("Download dependencies", Msg::SetUp)],
        _ => &[],
    }
}

fn rows(report: &CheckReport, verified: bool, details: bool, asking: bool) -> Column<'_, Message> {
    let colors = theme::colors();
    let mut rows = column![].spacing(6);
    for part in PARTS {
        let Some(said) = state(report, part, verified) else {
            continue;
        };
        let version = report
            .versions
            .iter()
            .find(|(held, _)| *held == part)
            .map_or("", |(_, version)| version.as_str());
        let tint = match said {
            "Ready" => colors.green,
            "Detected" | "Not checked" => colors.muted,
            _ => colors.red,
        };
        let mut line = row![
            text(label(part)).size(12).width(120),
            text(said).size(12).color(tint).width(100),
            container(muted(version)).width(Fill).clip(true),
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);
        if asking {
            let offered = actions(report, part)
                .iter()
                .map(|(name, msg)| secondary(name, Some(ask(msg.clone()))));
            line = line.push(container(uniform(offered).spacing(4.0).fill()).width(ACTIONS));
        }
        rows = rows.push(line);
        for finding in report.findings.iter().chain(&report.warnings) {
            if finding.component != part {
                continue;
            }
            rows = rows.push(muted(message(finding)));
            if details {
                rows = rows.push(muted(&finding.detail));
            }
        }
    }
    rows
}

/// What the button of the details says, when there are details it would show or
/// hide. A failure shows its own without being asked.
fn toggle(held: &State) -> Option<&'static str> {
    let (Phase::NeedsAction(report) | Phase::Ready(report)) = &held.phase else {
        return None;
    };
    let said = if held.details {
        "Hide details"
    } else {
        "Show details"
    };
    let mut findings = report.findings.iter().chain(&report.warnings);
    findings
        .any(|finding| PARTS.contains(&finding.component) && !finding.detail.is_empty())
        .then_some(said)
}

pub(in crate::studio) fn section(held: &State) -> Element<'_, Message> {
    let colors = theme::colors();
    let (title, tint) = match &held.phase {
        Phase::Idle => ("Not checked", colors.muted),
        Phase::Checking(_) => ("Checking…", colors.accent),
        Phase::NeedsAction(_) => ("Needs action", colors.red),
        Phase::AwaitingConsent(_) => ("Waiting for your consent", colors.accent),
        Phase::Installing(_, _) => ("Installing…", colors.accent),
        Phase::Verifying(_) => ("Verifying a build…", colors.accent),
        Phase::Ready(_) => ("Ready", colors.green),
        Phase::Failed(_) => ("Failed", colors.red),
        Phase::Canceled => ("Canceled", colors.muted),
    };
    let mut body = column![
        row![
            text("Authoring environment").size(13).color(colors.text),
            space::horizontal(),
            text(title).size(12).color(tint),
        ]
        .spacing(12)
        .align_y(iced::Alignment::Center)
    ]
    .spacing(8);
    if let Some(operation) = held.blocked {
        body = body.push(muted(operation.waits()));
    }
    let content: Option<Column<'_, Message>> = match &held.phase {
        Phase::NeedsAction(report) => Some(rows(report, false, held.details, true)),
        Phase::Failed(report) => Some(rows(report, false, true, false)),
        Phase::Ready(report) => Some(rows(report, true, held.details, false)),
        Phase::AwaitingConsent(plan) => {
            let mut content = column![rows(&plan.report, false, held.details, false)].spacing(6);
            content = content.push(muted("These commands will run:"));
            for step in &plan.steps {
                content = content.push(text(step.command_line()).size(12));
            }
            content = content.push(
                row![
                    muted("Terms:"),
                    uniform([
                        secondary("Rust licenses", Some(ask(Msg::Visit(Page::RustLicense)))),
                        secondary(
                            "Build Tools terms",
                            Some(ask(Msg::Visit(Page::BuildToolsTerms)))
                        ),
                    ])
                    .spacing(8.0),
                ]
                .spacing(8)
                .align_y(iced::Alignment::Center),
            );
            Some(content)
        }
        Phase::Installing(_, component) => {
            let mut content = column![muted(label(*component))].spacing(2);
            let from = held.said.len().saturating_sub(SHOWN);
            for line in held.said.iter().skip(from) {
                content = content.push(muted(line));
            }
            Some(content)
        }
        Phase::Idle | Phase::Checking(_) | Phase::Verifying(_) | Phase::Canceled => None,
    };
    if let Some(content) = content {
        body = body.push(container(scrollable(content).width(Fill)).max_height(HEIGHT));
    }
    let again = || secondary("Check again", Some(ask(Msg::Check)));
    let details = || toggle(held).map(|said| secondary(said, Some(ask(Msg::Details))));
    let copy = || secondary("Copy diagnostics", Some(ask(Msg::CopyDiagnostics)));
    let buttons = match &held.phase {
        Phase::Idle | Phase::Canceled => {
            uniform([secondary("Check environment", Some(ask(Msg::Check)))]).fill()
        }
        Phase::Checking(_) | Phase::Verifying(_) | Phase::Installing(..) => {
            uniform([secondary("Cancel", Some(ask(Msg::Cancel)))])
        }
        Phase::AwaitingConsent(_) => uniform([
            secondary("Not now", Some(ask(Msg::Decline))),
            primary("Install", Some(ask(Msg::Consent))),
        ]),
        Phase::NeedsAction(_) => {
            uniform([primary("Set up authoring", Some(ask(Msg::SetUp))), again()])
                .extend(details())
                .push(copy())
        }
        Phase::Ready(_) | Phase::Failed(_) => uniform([again()]).extend(details()).push(copy()),
    };
    body.push(buttons.spacing(8.0)).into()
}

#[cfg(test)]
mod tests {
    use super::toggle;
    use crate::studio::authoring::{Phase, State};
    use builder::{CheckReport, Component, Finding, FindingKind};

    fn report(detail: &str) -> CheckReport {
        CheckReport {
            warnings: vec![Finding {
                component: Component::Disk,
                kind: FindingKind::Unverified,
                detail: detail.to_owned(),
            }],
            ..CheckReport::default()
        }
    }

    #[test]
    fn details_are_offered_only_where_there_are_some_to_show_or_hide() {
        let mut held = State::default();
        for phase in [
            Phase::Ready(CheckReport::default()),
            Phase::NeedsAction(report("")),
            Phase::Failed(report("not measured")),
        ] {
            held.phase = phase;
            assert_eq!(toggle(&held), None);
        }
        for phase in [
            Phase::Ready(report("not measured")),
            Phase::NeedsAction(report("not measured")),
        ] {
            held.phase = phase;
            held.details = false;
            assert_eq!(toggle(&held), Some("Show details"));
            held.details = true;
            assert_eq!(toggle(&held), Some("Hide details"));
        }
    }
}
