//! The panel of a timeline: its tracks with what each gives at the head,
//! their keys over a ruler, and the numbers of what is chosen.

mod curve;
mod strip;

use super::declared::flat_owned;
use super::{property, section};
use crate::dropdown::pick_list;
use crate::studio::contents::{Bend, Msg, TimeMsg, TimePart};
use crate::studio::view::{action, icon_action};
use crate::studio::{Message, Studio};
use crate::uniform::uniform;
use crate::{icons::Icon, theme};
use iced::widget::{Column, canvas, checkbox, column, container, row};
use iced::widget::{scrollable, space, text, text_input};
use iced::{Element, Fill};
use strip::{LANE, RULER, Strip};
use visual::semantic::{Clock, Curve, Key, Timeline, Track, TrackSort};

const NAMES: u32 = 210;
const NUMBERS: u32 = 239;
/// What the parts of a value are called, by how many there are.
const PLACES: [&str; 4] = ["X", "Y", "Z", "W"];
const HUES: [&str; 4] = ["Red", "Green", "Blue", "Alpha"];
const HINT: &str = "Double click or Shift+click a track to add a key. Drag a key to move it, and the handles of a cubic one to bend it.";

const fn say(message: TimeMsg) -> Message {
    Message::Content(Msg::Time(message))
}

/// A sort of track to add, as the list shows it.
#[derive(Clone, Copy, PartialEq)]
struct Sort(TrackSort);

impl std::fmt::Display for Sort {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.0.label())
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Step(Clock);

impl std::fmt::Display for Step {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self.0 {
            Clock::Idle => "Each frame",
            Clock::Physics => "Each physics step",
        })
    }
}

/// A number with at most three decimals.
fn short(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    // A zero has no sign worth showing.
    (rounded + 0.0).to_string()
}

fn at_head(track: &Track, head: f64) -> String {
    let values = track.at(head);
    let lanes = values.iter().take(track.sort.lanes());
    lanes
        .map(|value| short(*value))
        .collect::<Vec<_>>()
        .join("  ")
}

fn muted(content: &str) -> Element<'_, Message> {
    text(content).size(11).color(theme::colors().muted).into()
}

fn named<'a>(name: &'a str, content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row![
        text(name).size(12).color(theme::colors().muted),
        space::horizontal(),
        content.into()
    ]
    .spacing(8)
    .align_y(iced::alignment::Vertical::Center)
    .into()
}

impl Studio {
    pub(super) fn timeline_view(&self) -> Element<'_, Message> {
        let content = self.content();
        let Some(held) = content.and_then(|held| held.timeline()) else {
            return self.timeline_choice();
        };
        let state = &self.contents.strip;
        let (track, key) = state.chosen(held);
        let chosen = track.map(|track| track.id);
        let height = strip::height(held, chosen);
        let drawn = canvas(Strip {
            held,
            track: chosen,
            key: key.map(|key| key.id),
            head: state.head,
        });
        let tracks = scrollable(
            row![
                self.track_names(held, chosen),
                drawn.width(Fill).height(height),
            ]
            .height(height),
        )
        .spacing(0);
        let tracks: Element<'_, Message> = if held.tracks.is_empty() {
            column![
                tracks,
                container(muted("Add a track to begin.")).padding([10, 14]),
            ]
            .into()
        } else {
            tracks.into()
        };
        row![
            container(tracks).width(Fill).height(Fill),
            container(space::vertical()).width(1).style(theme::divider),
            scrollable(self.numbers(held, track, key)).width(NUMBERS),
        ]
        .height(Fill)
        .into()
    }

    /// The timelines of the document, when none is open.
    fn timeline_choice(&self) -> Element<'_, Message> {
        let authoring = self.workspace.document().map(|held| held.authoring());
        let contents = authoring.map_or(&[][..], |held| &held.symbols().contents);
        let mut list = column![muted("Choose a timeline to see its tracks and keys.")].spacing(4);
        for content in contents.iter().filter(|held| held.timeline().is_some()) {
            let open = Message::Declare(crate::studio::declare::Act::Select(content.id));
            list = list.push(flat_owned(String::from(&*content.name), open, false, None));
        }
        if contents.iter().all(|held| held.timeline().is_none()) {
            list = list.push(muted(
                "The document has none. A class gets one from its own form, or from Variables in the Explorer.",
            ));
        }
        scrollable(list.padding(12)).width(Fill).into()
    }

    fn track_names<'a>(&'a self, held: &'a Timeline, chosen: Option<u8>) -> Element<'a, Message> {
        let head = self.contents.strip.head;
        let add = |sort: Sort| say(TimeMsg::AddTrack(sort.0));
        let sorts = TrackSort::ALL.map(Sort);
        let picker = pick_list(sorts, None::<Sort>, add)
            .placeholder("+  Track")
            .text_size(11)
            .padding([2, 8])
            .width(96);
        let top = row![
            crate::access::choice("Add a track", sorts.to_vec(), None, add, picker),
            space::horizontal(),
            text([&short(head), " s"].concat())
                .size(11)
                .color(theme::colors().accent),
        ]
        .align_y(iced::alignment::Vertical::Center);
        let top = container(top).height(RULER).padding([0, 8]);
        let mut names = column![top.align_y(iced::alignment::Vertical::Center)];
        for track in &held.tracks {
            let open = chosen == Some(track.id);
            let line = row![
                text(&*track.name)
                    .size(12)
                    .wrapping(iced::widget::text::Wrapping::None),
                space::horizontal(),
                text(at_head(track, head))
                    .size(11)
                    .color(theme::colors().muted)
                    .wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(6)
            .height(Fill)
            .align_y(iced::alignment::Vertical::Center);
            let press = crate::access::button(line)
                .padding([0, 8])
                .width(Fill)
                .height(LANE)
                .clip(true)
                .style(if open { theme::selected } else { theme::raised })
                .on_press(say(TimeMsg::Track(track.id)));
            let rest = strip::lane_height(track, chosen) - LANE;
            names = names.push(press).push(space::vertical().height(rest));
        }
        names.width(NAMES).into()
    }

    fn typed<'a>(&self, held: &Timeline, name: &'a str, part: TimePart) -> Element<'a, Message> {
        let shown = self.contents.strip.text(held, part);
        let input = text_input(name, &shown)
            .on_input(move |text| say(TimeMsg::Type(part, text)))
            .on_submit(say(TimeMsg::Commit(part)))
            .padding([4, 8])
            .size(12)
            .width(124);
        named(name, crate::access::field(name, input))
    }

    fn numbers<'a>(
        &'a self,
        held: &'a Timeline,
        track: Option<&'a Track>,
        key: Option<&'a Key>,
    ) -> Column<'a, Message> {
        let check = |label: &'a str, is: bool, change: fn(bool) -> TimeMsg| {
            let toggle = move |is| say(change(is));
            let shown = checkbox(is).label(label).on_toggle(toggle);
            crate::access::check("", is, Some(toggle(!is)), shown.size(14).text_size(12))
        };
        let steps = [Step(Clock::Idle), Step(Clock::Physics)];
        let now = Some(Step(held.clock));
        let clock = |step: Step| say(TimeMsg::Clock(step.0));
        let picker = pick_list(steps, now, clock).text_size(11).width(124);
        let clock = crate::access::choice("Moves", steps.to_vec(), now, clock, picker);
        let error = self.declarations.error.map(|why| {
            let why = text(why).size(11).color(theme::colors().red);
            Element::from(why)
        });
        let mut numbers = column![
            section("Timeline"),
            self.typed(held, "Length", TimePart::Length),
            named("Moves", clock),
            check("Loops", held.repeats, TimeMsg::Repeats),
            check("Starts by itself", held.starts, TimeMsg::Starts),
            column(error),
        ];
        if let Some(track) = track {
            numbers = numbers.push(self.track_numbers(held, track));
        }
        if let Some((track, key)) = track.zip(key) {
            numbers = numbers.push(self.key_numbers(held, track, key));
        }
        numbers.push(muted(HINT)).spacing(7).padding(12)
    }

    fn track_numbers<'a>(&'a self, held: &'a Timeline, track: &'a Track) -> Column<'a, Message> {
        let first = held.tracks.first().is_some_and(|held| held.id == track.id);
        let add = TimeMsg::AddKey(track.id, self.contents.strip.head);
        let remove = Some(say(TimeMsg::RemoveTrack));
        column![
            section("Track"),
            self.typed(held, "Name", TimePart::Track),
            property("Gives", track.sort.label()),
            action("Key at the head", Some(say(add))).width(Fill),
            uniform([
                icon_action(Icon::Minus, "", remove, false, false).name("Delete track"),
                action("↑", (!first).then(|| say(TimeMsg::RaiseTrack))).name("Move track up"),
            ])
            .fill(),
        ]
        .spacing(7)
    }

    fn key_numbers<'a>(
        &'a self,
        held: &'a Timeline,
        track: &'a Track,
        key: &'a Key,
    ) -> Column<'a, Message> {
        let mut numbers = column![
            section("Key"),
            self.typed(held, "Time", TimePart::Time),
            self.lanes(held, track, TimePart::Value),
        ]
        .spacing(7);
        if track.sort != TrackSort::Event {
            let bend = |bend| say(TimeMsg::Bend(bend));
            let now = Some(Bend::of(&key.curve));
            let picker = pick_list(Bend::ALL, now, bend).text_size(11).width(124);
            let all = Bend::ALL.to_vec();
            let picker = crate::access::choice("To the next", all, now, bend, picker);
            numbers = numbers.push(named("To the next", picker));
        }
        if matches!(key.curve, Curve::Cubic { .. }) {
            numbers = numbers
                .push(muted("Slope it arrives with, per second"))
                .push(self.lanes(held, track, TimePart::Arrive))
                .push(muted("Slope it leaves with, per second"))
                .push(self.lanes(held, track, TimePart::Leave));
        }
        numbers.push(action("Delete key", Some(say(TimeMsg::RemoveKey))).width(Fill))
    }

    fn lanes<'a>(
        &self,
        held: &Timeline,
        track: &Track,
        part: fn(usize) -> TimePart,
    ) -> Element<'a, Message> {
        let names: &[&'static str] = match track.sort {
            TrackSort::Color => &HUES,
            TrackSort::Float => &["Value"],
            _ => &PLACES,
        };
        let lanes = names.iter().take(track.sort.lanes()).enumerate();
        column(lanes.map(|(at, name)| self.typed(held, name, part(at))))
            .spacing(4)
            .into()
    }
}
