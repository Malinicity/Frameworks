//! The panel of a dialogue: its beats in the order they were made, each with
//! the fields it says and where it leads.

use crate::studio::contents::{BEATS_ID, Msg, TalkMsg, event_choices};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::theme;
use crate::uniform::uniform;
use iced::widget::{column, container, pick_list, row, scrollable, space, text, text_input};
use iced::{Element, Fill};
use std::fmt;
use visual::semantic::{Act, Answer, Beat, Dialogue, Field, Part};

/// A dialogue offered to a call, or a row to an action, shown by its name.
#[derive(Clone, PartialEq)]
struct Named {
    id: u32,
    name: String,
}

impl fmt::Display for Named {
    fn fmt(&self, shown: &mut fmt::Formatter<'_>) -> fmt::Result {
        shown.write_str(&self.name)
    }
}

const WIDE: u32 = 260;
const NARROW: u32 = 120;
/// The one width of the buttons that take something of a card away.
const REMOVE: u32 = 120;

fn wrapped<'a>(items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    row(items).spacing(8).wrap().into()
}

fn muted<'a>(content: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    text(content).size(11).color(theme::colors().muted).into()
}

const fn say(message: TalkMsg) -> Message {
    Message::Content(Msg::Talk(message))
}

const fn kind(beat: &Beat) -> &'static str {
    match beat {
        Beat::Say { .. } => "Line",
        Beat::Offer { .. } => "Answers",
        Beat::Ask { .. } => "Typed answer",
        Beat::Wait { .. } => "Wait",
        Beat::Call { .. } => "Call",
        Beat::Event { .. } => "Wait for event",
        Beat::Do { .. } => "Action",
        Beat::Branch { .. } => "Branch",
    }
}

impl Studio {
    pub(in crate::studio) fn dialogue_view(&self) -> Element<'_, Message> {
        let Some(held) = self.content().and_then(|held| held.dialogue()) else {
            let hint = text("Choose a dialogue to see its beats.").size(12);
            return container(hint).padding(14).into();
        };
        let commands = uniform([
            action("+  Line", Some(say(TalkMsg::Add("say")))),
            action("+  Answers", Some(say(TalkMsg::Add("offer")))),
            action("+  Typed answer", Some(say(TalkMsg::Add("ask")))),
            action("+  Wait", Some(say(TalkMsg::Add("wait")))),
            action("+  Call", Some(say(TalkMsg::Add("call")))),
            action("+  Event", Some(say(TalkMsg::Add("event")))),
            action("+  Action", Some(say(TalkMsg::Add("do")))),
            action("+  Branch", Some(say(TalkMsg::Add("branch")))),
        ]);
        let toolbar = column![commands, muted("Beat 0 begins the conversation. A line takes {0} (what slot 0 holds, typed or a number), {#0} (a number kept for good), {pause 0.5}, {speed 30}, {effect 2}, {glossary 5}.")]
            .spacing(4)
            .padding([4, 10]);
        let mut beats = column![].spacing(6).padding([4, 10]);
        for (at, beat) in held.beats.iter().enumerate() {
            beats = beats.push(self.beat_card(held, at, beat));
        }
        if held.beats.is_empty() {
            beats = beats.push(muted("No beats yet. Add a line to begin."));
        }
        let beats = scrollable(beats).id(BEATS_ID).height(Fill).width(Fill);
        column![toolbar, self.refusal_line(), beats].into()
    }

    fn beat_card<'a>(&'a self, held: &Dialogue, at: usize, beat: &Beat) -> Element<'a, Message> {
        let mut card = column![
            row![
                text([&at.to_string(), "  ", kind(beat)].concat()).size(12),
                space::horizontal(),
                action("Delete", Some(say(TalkMsg::Remove(at)))).width(REMOVE),
            ]
            .align_y(iced::alignment::Vertical::Center)
        ]
        .spacing(4);
        let _ = held;
        let mut line: Vec<Element<'a, Message>> = Vec::new();
        let mut answer = None;
        for field in beat.fields() {
            if let Part::Answer(on, _) = field.part
                && answer != Some(on)
            {
                card = card.push(wrapped(std::mem::take(&mut line)));
                let remove = action(
                    "Delete answer",
                    Some(say(TalkMsg::RemoveAnswer(at, usize::from(on)))),
                )
                .width(REMOVE);
                let head = row![muted(answers(on)), space::horizontal(), remove]
                    .align_y(iced::alignment::Vertical::Center);
                card = card.push(head);
                answer = Some(on);
            }
            let event = match beat {
                Beat::Do { act, .. }
                    if matches!(act, Act::QuestEvent(_)) && field.part == Part::Key =>
                {
                    self.event(at, *act)
                }
                _ => None,
            };
            line.push(match event {
                Some(event) => event,
                None => self.field(at, &field),
            });
        }
        card = card.push(wrapped(line));
        if matches!(beat, Beat::Offer { .. }) {
            card = card.push(action("+  Answer", Some(say(TalkMsg::AddAnswer(at)))));
        }
        let shown = self.contents.talk.shown == Some(at);
        container(card)
            .padding(8)
            .width(Fill)
            .style(move |_| {
                let mut style = theme::surface(theme::colors().panel);
                if shown {
                    style.border.color = theme::colors().accent;
                    style.border.width = 1.0;
                }
                style
            })
            .into()
    }

    fn field<'a>(&'a self, at: usize, field: &Field) -> Element<'a, Message> {
        let part = field.part;
        let label = text(field.label).size(11).color(theme::colors().muted);
        if part == Part::Target {
            return column![label, self.target(at, field)].spacing(2).into();
        }
        let input: Element<'a, Message> = if field.choices.is_empty() {
            let shown = self.contents.talk.text(at, part, &field.value);
            let width = if wide(part) { WIDE } else { NARROW };
            let input = text_input(field.label, &shown)
                .on_input(move |text| say(TalkMsg::Type(at, part, text)))
                .on_submit(say(TalkMsg::Commit(at, part)))
                .padding([4, 8])
                .size(12)
                .width(width);
            crate::access::field(field.label, input)
        } else {
            let now = field
                .choices
                .iter()
                .copied()
                .find(|word| **word == *field.value);
            let pick = move |word: &'static str| say(TalkMsg::Pick(at, part, word));
            let picker = pick_list(field.choices, now, pick)
                .text_size(11)
                .width(NARROW);
            crate::access::choice(field.label, field.choices.to_vec(), now, pick, picker)
        };
        column![label, input].spacing(2).into()
    }
}

impl Studio {
    /// The dialogues of the document, to choose the one a call runs by name.
    fn target<'a>(&'a self, at: usize, field: &Field) -> Element<'a, Message> {
        let symbols = self
            .workspace
            .document()
            .map(|held| held.authoring().symbols());
        let contents = symbols.iter().flat_map(|held| held.contents.iter());
        let offered: Vec<Named> = contents
            .filter(|held| held.dialogue().is_some())
            .map(|held| Named {
                id: held.id.number(),
                name: held.name.to_string(),
            })
            .collect();
        let now = offered
            .iter()
            .find(|held| held.id.to_string() == field.value)
            .cloned();
        let pick = move |held: Named| say(TalkMsg::Call(at, held.id));
        let picker = pick_list(offered.clone(), now.clone(), pick)
            .placeholder("Choose a dialogue")
            .text_size(11)
            .width(WIDE);
        crate::access::choice(field.label, offered, now, pick, picker)
    }

    /// The events of the game a build takes, to choose the one an action makes happen by
    /// name. None without a table of events, where the key is a number of the game's own.
    fn event<'a>(&'a self, at: usize, act: Act) -> Option<Element<'a, Message>> {
        let reads = act.reads()?;
        let symbols = self.workspace.document()?.authoring().symbols();
        let names: Vec<&str> = (reads.1..)
            .map_while(|id| symbols.row_name(reads, id))
            .collect();
        if names.is_empty() {
            return None;
        }
        let accepted = compiler::accepted_events(symbols);
        let (offered, now) = event_choices(&names, accepted.as_deref(), act.key());
        let named = |(id, name)| Named { id, name };
        let offered: Vec<Named> = offered.into_iter().map(named).collect();
        let now = now.map(named);
        let pick = move |held: Named| say(TalkMsg::Row(at, held.id));
        let picker = pick_list(offered.clone(), now.clone(), pick)
            .placeholder("Choose an event")
            .text_size(11)
            .width(WIDE);
        let chosen = crate::access::choice("Event", offered, now, pick, picker);
        Some(column![muted("Event"), chosen].spacing(2).into())
    }
}

const fn wide(part: Part) -> bool {
    matches!(
        part,
        Part::Text | Part::Answer(_, Answer::Text | Answer::Disabled)
    )
}

fn answers(at: u8) -> String {
    ["Answer ", &(u16::from(at) + 1).to_string()].concat()
}
