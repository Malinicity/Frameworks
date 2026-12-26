//! The panel of a state machine of animations: its states, aliases, transitions
//! and parameters as an outline, and the preview and the fields of the chosen
//! one. What is wrong is marked and said at the part it is about.

use super::choices::muted;
use crate::access::button;
use crate::studio::contents::{
    MachineChosen, MachineMsg, MachinePick, MachineTry, Msg, machine_issues, machine_state,
    machine_when,
};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, container, row, scrollable, text};
use iced::{Element, Fill, FillPortion};
use visual::semantic::{Animation, ParameterValue, PartId, Symbols};

mod fields;
mod preview;

const fn say(message: MachineMsg) -> Message {
    Message::Content(Msg::Machine(message))
}

/// A line of the outline, marked when something is wrong with its part.
fn line_of(broken: bool, parts: &[&str]) -> String {
    let mark = if broken { "! " } else { "" };
    [mark, &parts.concat()].concat()
}

fn entry<'a>(name: String, part: Option<PartId>, chosen: Option<PartId>) -> Element<'a, Message> {
    let style = if part == chosen {
        theme::selected
    } else {
        theme::raised
    };
    button(text(name).size(12))
        .padding([4, 8])
        .width(Fill)
        .style(style)
        .on_press(say(MachineMsg::Open(part)))
        .into()
}

impl Studio {
    pub(in crate::studio) fn machine_view(&self) -> Element<'_, Message> {
        let held = self.content().and_then(|held| held.animation());
        let symbols = self.workspace.document();
        let symbols = symbols.map(|held| held.authoring().symbols());
        let Some((machine, symbols)) = held.zip(symbols) else {
            let hint = text("Choose a state machine to see its states.").size(12);
            return container(hint).padding(14).into();
        };
        crate::access::reachable(|| self.machine_panel(symbols, machine))
    }

    fn machine_panel<'a>(
        &'a self,
        symbols: &'a Symbols,
        machine: &'a Animation,
    ) -> Element<'a, Message> {
        let chosen = self.contents.animation.chosen(machine);
        let mut shown = column![];
        if let Some(preview) = self.machine_preview() {
            shown = shown.push(self.preview_view(machine, preview));
        }
        let body = row![
            scrollable(self.machine_outline(symbols, machine, chosen.id()))
                .height(Fill)
                .width(FillPortion(1)),
            scrollable(shown.push(self.part_fields(symbols, machine, chosen)))
                .height(Fill)
                .width(FillPortion(3)),
        ];
        column![
            self.machine_tools(machine, chosen),
            self.refusal_line(),
            body
        ]
        .into()
    }

    fn machine_tools<'a>(
        &self,
        machine: &Animation,
        chosen: MachineChosen<'_>,
    ) -> Element<'a, Message> {
        let joins = (machine.states.len() > 1).then(|| say(MachineMsg::AddTransition));
        let open = MachinePick::NewParameter;
        let preview = if self.machine_preview().is_some() {
            "Close preview"
        } else {
            "Preview"
        };
        let (delete, deletes) = match chosen {
            MachineChosen::Machine => ("Delete", false),
            MachineChosen::State(held) if held.motion.alias().is_some() => ("Delete alias", true),
            MachineChosen::State(held) => ("Delete state", held.id != machine.entry),
            MachineChosen::Layer(_) => ("Delete layer", true),
            MachineChosen::Transition(_) => ("Delete transition", true),
            MachineChosen::Parameter(_) => ("Delete parameter", true),
        };
        let commands = uniform([
            action("+  State", Some(say(MachineMsg::AddState))),
            action("+  Transition", joins),
            action("+  Parameter…", Some(say(MachineMsg::Pick(open)))),
            action("+  Alias", Some(say(MachineMsg::AddAlias))),
            action("+  Layer", Some(say(MachineMsg::AddLayer))),
            action(delete, deletes.then(|| say(MachineMsg::Delete))),
            action(preview, Some(say(MachineMsg::Try(MachineTry::Toggle)))),
        ]);
        column![
            commands,
            muted("The game builds an AnimationTree of these.")
        ]
        .spacing(4)
        .padding([4, 10])
        .into()
    }

    fn machine_outline<'a>(
        &self,
        symbols: &Symbols,
        machine: &Animation,
        chosen: Option<PartId>,
    ) -> Element<'a, Message> {
        let issues = machine_issues(symbols, machine);
        let broken = |part: Option<PartId>| issues.iter().any(|issue| issue.part == part);
        let class = machine.class.and_then(|class| symbols.class(class));
        let class = class.map_or("no class", |class| &*class.name);
        let whole = line_of(broken(None), &["Machine  · ", class]);
        let mut outline = column![entry(whole, None, chosen), muted("States")]
            .spacing(2)
            .padding([4, 10]);
        let active = self.machine_preview().map(|held| held.active(machine));
        for state in &machine.states {
            let starts = if state.id == machine.entry {
                "  · starts here"
            } else if state.motion.alias().is_some() {
                "  · alias"
            } else {
                ""
            };
            let now = if active == Some(state.id) {
                "  · active"
            } else {
                ""
            };
            let name = line_of(broken(Some(state.id)), &[&state.name, starts, now]);
            outline = outline.push(entry(name, Some(state.id), chosen));
        }
        outline = outline.push(muted("Transitions"));
        for held in &machine.transitions {
            let name = line_of(
                broken(Some(held.id)),
                &[
                    machine_state(machine, held.from),
                    " → ",
                    machine_state(machine, held.to),
                    "  · ",
                    &machine_when(machine, held.condition),
                ],
            );
            outline = outline.push(entry(name, Some(held.id), chosen));
        }
        outline = outline.push(muted("Parameters"));
        for held in &machine.parameters {
            let starts = match held.start {
                ParameterValue::Flag(true) => String::from("true"),
                ParameterValue::Flag(false) => String::from("false"),
                ParameterValue::Number(start) => start.get().to_string(),
            };
            let parts = [&*held.name, "  · starts ", &starts];
            let name = line_of(broken(Some(held.id)), &parts);
            outline = outline.push(entry(name, Some(held.id), chosen));
        }
        outline = outline.push(muted("Layers, the lowest first"));
        for held in &machine.layers {
            let blend = if held.additive {
                "  · adds"
            } else {
                "  · replaces"
            };
            let name = line_of(broken(Some(held.id)), &[&held.name, blend]);
            outline = outline.push(entry(name, Some(held.id), chosen));
        }
        outline.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_a_part_with_something_wrong_is_marked() {
        assert_eq!(
            line_of(false, &["Idle", "  · starts here"]),
            "Idle  · starts here"
        );
        assert_eq!(line_of(true, &["Run"]), "! Run");
    }
}
