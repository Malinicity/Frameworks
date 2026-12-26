//! The async trace: what each wait did, the newest first. Continuations are
//! told apart by number and linked to the one whose code armed them. None of
//! it is a call stack.

use super::recorded::{cell, said};
use crate::studio::run::Msg;
use crate::studio::{Message, Studio};
use crate::theme;
use debugger::{WaitEvent, WaitKind};
use iced::widget::{column, row, text};
use iced::{Element, Fill};

const fn word(kind: WaitKind) -> &'static str {
    match kind {
        WaitKind::Armed => "Await",
        WaitKind::Resumed => "Resume",
        WaitKind::TimedOut => "Resume · timed out",
        WaitKind::Lost => "Resume · target gone",
        WaitKind::Cancelled => "Cancel",
        WaitKind::Released => "Cancel · instance freed",
        WaitKind::Refused => "Refused · no place",
        WaitKind::Finished => "End",
        WaitKind::Failed => "End · fault",
    }
}

/// The time since the first event of the run.
fn at(ns: u64) -> String {
    let millis = (ns / 1_000_000 % 1000).to_string();
    let seconds = (ns / 1_000_000_000).to_string();
    let zeros = match millis.len() {
        1 => "00",
        2 => "0",
        _ => "",
    };
    [&seconds, ".", zeros, &millis, " s"].concat()
}

impl Studio {
    pub(super) fn trace_view(&self) -> Element<'_, Message> {
        let traced = &self.run.traced;
        let mut heading = column![said(
            "What each wait did, newest first. A number is one continuation; \"from\" is the one whose code armed it. This is not a call stack."
        )]
        .spacing(4);
        if traced.dropped > 0 {
            let lost = [&traced.dropped.to_string(), " events were dropped"].concat();
            heading = heading.push(text(lost).size(12).color(theme::colors().accent));
        }
        if traced.events.is_empty() {
            heading = heading.push(self.nothing_recorded("No wait has done anything yet."));
        }
        let count = traced.events.len();
        self.recorded_list(heading.into(), count, move |line| {
            let event = traced.events.get(count.checked_sub(line + 1)?)?;
            Some(self.wait_line(event))
        })
    }

    /// One event: its node leads to the wait, its cause to the wait that
    /// armed what caused it.
    fn wait_line(&self, event: &WaitEvent) -> Element<'_, Message> {
        let traced = &self.run.traced;
        let chosen = traced.chosen == Some(event.token);
        let target = self.run.target_at(event.site);
        let mut name = self.recorded_name(target);
        if target.is_some_and(|held| self.run.since.stale(held)) {
            name.push_str(" · changed since the build");
        }
        // Without the event that armed it, the line still leads to its node.
        let open = match traced.site_of(event.token) {
            Some(_) => Some(Message::Run(Msg::Follow(event.token))),
            None => target.map(crate::studio::build::Target::message),
        };
        let node = crate::access::button(text(name).size(12))
            .padding([3, 8])
            .width(Fill)
            .style(if chosen {
                theme::selected
            } else {
                theme::raised
            })
            .on_press_maybe(open);
        let cause: Element<'_, Message> = match event.cause {
            0 => cell("engine or signal", 110),
            cause => {
                let label = ["from #", &cause.to_string()].concat();
                match traced.site_of(cause) {
                    Some(_) => iced::widget::container(
                        crate::access::button(text(label).size(12))
                            .padding([3, 8])
                            .width(Fill)
                            .style(theme::control)
                            .on_press(Message::Run(Msg::Follow(cause))),
                    )
                    .width(110)
                    .into(),
                    None => cell(label, 110),
                }
            }
        };
        let instance = match event.instance {
            0 => String::new(),
            held => ["instance ", &held.to_string()].concat(),
        };
        row![
            cell(at(event.at_ns), 70),
            cell(word(event.kind), 150),
            cell(["#", &event.token.to_string()].concat(), 50),
            node,
            cause,
            cell(instance, 130),
        ]
        .spacing(8)
        .align_y(iced::alignment::Vertical::Center)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::at;

    #[test]
    fn a_time_is_told_to_the_millisecond() {
        assert_eq!(at(0), "0.000 s");
        assert_eq!(at(5_000_000), "0.005 s");
        assert_eq!(at(12_045_000_000), "12.045 s");
    }
}
