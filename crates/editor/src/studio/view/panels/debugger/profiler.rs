//! The profiler: what each node, function or graph cost since the game
//! started, the costliest first.

use super::recorded::{cell, said};
use crate::studio::run::{Msg, Scope};
use crate::studio::view::{action, chip};
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use debugger::{Cost, Profile};
use iced::widget::{column, container, row, space, text};
use iced::{Element, Fill};

const CALLS: u32 = 70;
const TIME: u32 = 80;
const ALLOCS: u32 = 90;

/// A time in the largest unit it has one of, to the hundredth.
fn duration(ns: u64) -> String {
    let (unit, name) = match ns {
        0..1_000 => return [&ns.to_string(), " ns"].concat(),
        1_000..1_000_000 => (1_000, " µs"),
        1_000_000..1_000_000_000 => (1_000_000, " ms"),
        _ => (1_000_000_000, " s"),
    };
    scaled(ns, unit, name)
}

/// What the two columns of allocations are, and what they leave out.
const ALLOCATIONS: &str = "Rust allocations and Rust bytes are what Rust code in the game library asked of its allocator, what it calls included. Allocations of the engine cannot be measured and are not in them.";

/// What a row of a class adds up.
const CLASSES: &str = "A class row adds up the functions its instances ran, inherited ones included, each with what it calls: a function calling another of the class counts both.";

/// A number of bytes in the largest unit it has one of, to the hundredth.
fn size(bytes: u64) -> String {
    let (unit, name) = match bytes {
        0..1_024 => return [&bytes.to_string(), " B"].concat(),
        1_024..1_048_576 => (1_024, " KiB"),
        1_048_576..1_073_741_824 => (1_048_576, " MiB"),
        _ => (1_073_741_824, " GiB"),
    };
    scaled(bytes, unit, name)
}

/// `number` in units of `unit`, to the hundredth.
fn scaled(number: u64, unit: u64, name: &str) -> String {
    let hundredths = (number % unit) * 100 / unit;
    let zero = if hundredths < 10 { "0" } else { "" };
    let whole = (number / unit).to_string();
    [&whole, ".", zero, &hundredths.to_string(), name].concat()
}

/// What measuring took and what it could not.
fn sampling(profile: &Profile) -> String {
    [
        "Sampling overhead ",
        &duration(profile.overhead_ns()),
        " · ",
        &profile.probes.to_string(),
        " probes of ",
        &duration(profile.probe_ns),
        " · ",
        &profile.lost.to_string(),
        " activations dropped as too deep to time · ",
        &profile.held.to_string(),
        " not timed as the debugger held the game",
    ]
    .concat()
}

/// A time of `cost`, which has none when the debugger held the game during
/// all its runs.
fn spent(cost: &Cost, nanoseconds: u64) -> String {
    if cost.timed() == 0 {
        String::from("-")
    } else {
        duration(nanoseconds)
    }
}

impl Studio {
    pub(super) fn profiler_view(&self) -> Element<'_, Message> {
        let traced = &self.run.traced;
        let scopes = uniform(Scope::ALL.map(|scope| {
            let choose = Message::Run(Msg::Scope(scope));
            chip(scope.label(), Some(choose), scope == self.run.scope)
        }));
        let export = traced.profile.as_ref();
        let export = action("Export CSV…", export.map(|_| Message::Run(Msg::Export)));
        let top = row![scopes, space::horizontal(), export]
            .spacing(6)
            .align_y(iced::alignment::Vertical::Center);
        let mut heading = column![top].spacing(4);
        match &traced.profile {
            Some(profile) => {
                heading = heading
                    .push(said(sampling(profile)))
                    .push(said(ALLOCATIONS));
                if self.run.scope == Scope::Classes {
                    heading = heading.push(said(CLASSES));
                }
                heading = heading.push(
                    row![
                        // Over the words of the buttons under it.
                        container(text("Name").size(12)).padding([0, 8]).width(Fill),
                        cell("Calls", CALLS),
                        cell("Total", TIME),
                        cell("p50", TIME),
                        cell("p95", TIME),
                        cell("p99", TIME),
                        cell("Rust allocs", ALLOCS),
                        cell("Rust bytes", TIME),
                    ]
                    .spacing(8),
                );
            }
            None => {
                heading = heading.push(self.nothing_recorded("Nothing has been counted yet."));
            }
        }
        let rows = traced.rows(self.run.scope);
        self.recorded_list(heading.into(), rows.len(), move |line| {
            let held = rows.get(line)?;
            let mut name = match &held.class {
                Some((class, document)) => self.class_name(class, *document),
                None => self.recorded_name(held.target),
            };
            let untimed = held.cost.calls.saturating_sub(held.cost.timed());
            if untimed > 0 {
                name.push_str(" · ");
                name.push_str(&untimed.to_string());
                name.push_str(" not timed");
            }
            if held.continuation {
                name.push_str(" · after its wait");
            }
            if held
                .target
                .is_some_and(|target| self.run.since.stale(target))
            {
                name.push_str(" · changed since the build");
            }
            let open = held.target.map(crate::studio::build::Target::message);
            let name = crate::access::button(text(name).size(12))
                .padding([3, 8])
                .width(Fill)
                .style(theme::raised)
                .on_press_maybe(open);
            let cost = &held.cost;
            let line = row![
                name,
                cell(cost.calls.to_string(), CALLS),
                cell(spent(cost, cost.total_ns), TIME),
                cell(spent(cost, cost.percentile(50)), TIME),
                cell(spent(cost, cost.percentile(95)), TIME),
                cell(spent(cost, cost.percentile(99)), TIME),
                cell(cost.rust_allocations.to_string(), ALLOCS),
                cell(size(cost.rust_bytes), TIME),
            ]
            .spacing(8)
            .align_y(iced::alignment::Vertical::Center);
            Some(line.into())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{duration, size};

    #[test]
    fn a_size_is_told_in_the_unit_it_has_one_of() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(1_023), "1023 B");
        assert_eq!(size(1_536), "1.50 KiB");
        assert_eq!(size(2_621_440), "2.50 MiB");
    }

    #[test]
    fn a_duration_is_told_in_the_unit_it_has_one_of() {
        assert_eq!(duration(999), "999 ns");
        assert_eq!(duration(1_005), "1.00 µs");
        assert_eq!(duration(1_050), "1.05 µs");
        assert_eq!(duration(2_500_000), "2.50 ms");
        assert_eq!(duration(61_000_000_000), "61.00 s");
    }
}
